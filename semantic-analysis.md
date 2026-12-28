# Semantic analysis roadmap

This document records the semantic analysis phase: its retained interfaces,
implementation choices, validation evidence and staged roadmap. It is a staged front end, not a C99 conformance claim.
The syntax boundary remains the one in [parser-roadmap.md](parser-roadmap.md).

## Purpose and phase placement

C99 translation phase 7 (§5.1.1.2p1, printed p. 10, PDF p. 22) includes both
syntax and semantics. The batch pipeline first completes preprocessing and
parsing. `pipeline::analyze_translation_unit` then consumes the immutable
`ParsedTranslationUnit`. The parser retains its own typedef-name classification;
semantic lookup is independent, with no feedback to parser frames.

The default CLI and the measured diagnostic adapter invoke semantic analysis.
`--semantic-types` uses the `--syntax-tree` conventions: one item per line,
lowercase `key=value` fields with inapplicable ones omitted, quoted values
other than plain words, and two-space indentation (a `[depth=N]` prefix past
32 levels). A `target` line precedes the scope tree, printed in creation
order with each scope nested under its parent; prototype scopes are omitted.
Within a scope, tag declarations come first (with members, bit offsets and
widths, and the names anonymous members contribute, at the tag's last
declaration; enums show their compatible type), then ordinary binding
occurrences in lexical order with C-like abstract type spelling, linkage,
object duration, parameter `static` minimums and available size/alignment.
Resolved type names, typed expressions and contextual conversions follow;
conversions are listed by expression ordinal, each expression's in the order
they were applied.
Expression ordinals follow deterministic child-before-parent traversal; no host
address is printed, and source locations are not yet shown. `--tokens`,
`--syntax-tree` and `--raw-syntax` stop
at their existing phases and retain their previous output contracts.

Diagnostics enter the existing pending FIFO after preprocessing and parser
errors. The existing reporter continues ordering parser source runs and folding
errors at identical provenance. Semantic errors retain discovery order (including
nested specifiers before their containing declaration), appended after parser
errors. Their primary labels point to syntax provenance, names come from source
spellings, and redeclaration errors include a previous-declaration label. They
use `SemanticErrorKind` and `ToDiagnostic`, with C99 notes, rather than strings
as error identities. No new rendering/normalization path exists.

`SemanticTranslationUnit.errors` counts the error-severity diagnostics semantic
analysis reported; warnings do not count. `Context::error_count()` counts
error-severity diagnostics from every phase, pending or already drained by a
reporter, and excludes withdrawn or suppressed ones. Lowering calls
`SemanticTranslationUnit::lowerable(&Context)`, which holds only when both are
zero. Because an unmodeled extension can still yield an unanalyzed type without
a diagnostic, lowering also rejects any type for which `Types::unanalyzed`
holds.

## Storage and traversal

The translation-unit arena (`'tu`) retains canonical type nodes, nominal tag
identities and completion cells, record members with byte/bit offsets and per-record member-name tables, binding
occurrences, semantic scope identities, resolved type names, and parameter
metadata (including array `static` minimums), tag declaration occurrences, typed
expression results and conversion records. A backend can retain this graph
without retaining a semantic analyzer. The syntax tree remains separately available.
`semantic_analysis` re-exports the retained vocabulary to the crate: the type
graph (`Types`, `TypeId`, `TypeKind`, `Tag`, `TagKind`, `Member`, `Field`,
`FieldPath`, `Parameter`, `ArrayBound`, `Layout`, `Scalar`), expression records
(`ExpressionInfo`, `ValueCategory`, `Conversion`, `ConversionKind`,
`ConstantClass`, `Integer`, `Floating`) and declarations (`Binding`,
`BindingKind`, `Linkage`, `Duration`, `Scope`, `ScopeKind`, `Definition`,
`DefinitionKind`). The retained `Types` answers `kind`, `tag`, `layout`,
`non_atomic` and `unanalyzed` without the working interner.

The semantic working arena (`'s`) owns continuations, value stacks, interning
lookup, visible-binding lookup, linkage lookup and scope restoration lists. It
is dropped before returning `SemanticTranslationUnit<'tu>`. Retained values have
no destruction requirements. Assembler labels are decoded and inherited in
semantic completion; lowering receives finalized entity and symbol requests.
Attribute and calling-convention meanings are retained as symbol facts and
capability refusals (see [GNU entity attributes](#gnu-entity-attributes-and-cleanup-regions-2026-10-14)).
Collections use the repository's arena-backed
`ArenaMap`/`ArenaVec`; no compiler global allocator collections are introduced.

One explicit `Work` stack composes specifier resolution, declarator construction,
parameter lists, nested record/enum definitions, integer evaluation, initializers
and statement discovery. Parenthesized declarators never recurse in Rust.
Expression discovery/evaluation and scope traversal are also iterative.
String initialization retains the destination element type by expression syntax
identity, so lowering shares the whole-array classification for narrow and wide
literals, including optional braces and arrays completed from the string
(C99 §6.7.8p14-15, printed p. 126, PDF p. 138).
Compatibility/composite construction and type inspection have their own explicit
postorder stacks. Parameter/member lists accumulate in scratch cons cells, then
copy once into retained storage. Ordinary/tag lookup is expected O(1) per lookup;
scope exit costs the number of introduced entries.

The intended cost is linear in visited syntax plus retained output, with these
explicit exceptions: compatibility/composite checking can revisit shared typedef
graphs on repeated redeclarations; layout queries strip shared array derivations;
qualified array typedef construction traverses those derivations. These operations
are linear in the queried type graph, not necessarily just newly written syntax.
Conditional integer models and ICE operand eligibility are cached by syntax identity; deep conditional chains do not repeatedly scan their tails. No native-stack depth limit is imposed by semantic traversal; the emission model's fold evaluator and `noreturn` type walk recurse instead, bounded at 64 levels, and leave deeper forms unfolded or returning (see the emission model below).

## Type graph and target data model

`TypeId` pairs an unqualified interned node index with a qualifier bitset. Scalar,
pointer, array and function shapes are hash-consed using immediate child identities;
hashing never recursively descends a type. Distinct tagged types are nominal even
when their layouts match. Tag completion updates only retained member/layout cells,
so pointers formed before a record definition keep the same identity.

The graph represents all C99 scalar types including the three complex types,
qualified pointers, constant/incomplete/variable/prototype-star arrays, prototype
and unprototyped functions, ellipsis, and nominal struct/union/enum types. Function
parameter identities use adjusted, top-level-unqualified types; declared parameter
bindings retain their qualifiers. Array typedef qualification reaches its element
type (§6.7.3p8). Function typedef qualifiers warn about the C99 undefined behavior and are ignored; pointer qualifiers remain meaningful. Prototype parameter/tag scope is separate from file scope; a
function definition installs its parameter bindings and parameter-list tags and
enumerators in the outer body scope. `ScopeKind::Function` names that semantic
owner: ordinary names there have C99 block scope, while the distinct label
namespace has function scope; GNU local labels additionally have lexical scope.
Each aggregate has a separate member namespace.
An anonymous structure or union member (C11 §6.7.2.1p13; an extension in C99
and GNU modes, and with MSVC anonymous structures also a tagged or typedef
record) is retained as an unnamed `Member` marked anonymous; its names join the
containing namespace, where duplicates are diagnosed, and initialization treats
it as a subobject.
Anonymous-member paths share retained index chains: each enclosing record
prepends one node, so deep nesting does not copy every descendant path.
Labels are reserved to the function statement stage and are not yet resolved.

`src/target.rs` is the target seam, selected through
`CompilerConfiguration::with_target` and the CLI's `--target`. The target flows
through the shared context to the preprocessor and type interner; no global
state or host `long` representation selects C types. The default GNU Linux
inspection label remains `x86_64-sysv-lp64` for snapshot compatibility.

| Triple | Model / long | long double size / align / precision | wchar / wint | size / ptrdiff / intmax | va_list |
| --- | --- | --- | --- | --- | --- |
| x86_64-unknown-linux-gnu | LP64 / 8 | 16 / 16 / x87 64-bit significand | int / unsigned int | unsigned long / long / long | one 24-byte, 8-aligned SysV record array |
| x86_64-unknown-linux-musl | LP64 / 8 | 16 / 16 / x87 64-bit significand | int / unsigned int | unsigned long / long / long | same SysV array |
| x86_64-w64-windows-gnu | LLP64 / 4 | 16 / 16 / x87 64-bit significand | unsigned short / unsigned short | unsigned long long / long long / long long | char pointer |
| x86_64-pc-windows-msvc | LLP64 / 4 | 8 / 8 / binary64 | unsigned short / unsigned short | unsigned long long / long long / long long | char pointer |

All four have 8-bit signed plain char, 1-byte bool/char, 2-byte short, 4-byte
int/float, 8-byte long-long/double/pointer, and natural scalar alignment.
Complex sizes are twice the real size, with real alignment. `int64_t` is long
on Linux and long long on Windows; the frozen macros also select exact/least/
fast unsigned aliases, intptr, uintmax and sig_atomic types. The embedded
`stdint.h` follows Clang's **freestanding** typedef choices; a hosted library
may choose different fast aliases in its own header (for example glibc).

Integer candidate selection and both semantic integer-evaluation paths use
target widths while keeping fundamental ranks distinct. Packed literal storage
can hold 64-bit values even for a 32-bit target long. Phase-4 intmax arithmetic
is 64-bit on every supported target. L-prefixed strings have int elements and
UTF-32 execution units on Linux, unsigned-short elements and UTF-16 execution
units on Windows. `u8`, `u` and `U` strings have `char` (C23: `unsigned char`,
`char8_t`), `unsigned short` (`char16_t`) and `unsigned int` (`char32_t`)
elements with UTF-8, UTF-16 and UTF-32 units on every target
(`Context::encoded_literal_units`), complete arrays of unknown size, and
initialize only arrays of their own element type (C11 §6.4.5p6, §6.7.9p15);
`u` and `U` character constants have `char16_t` and `char32_t` type, and a
`u8` constant `char8_t`. Source literal units remain intact for inspection;
`Context::wide_literal_units` supplies execution units, including surrogate
pairs, and semantic string bounds count those units. Linux numeric wide
character escapes are sign-extended from wchar_t before intmax preprocessing
arithmetic and semantic evaluation. The legacy nonnegative narrow-byte `#if`
choice is retained (C99 6.10.1p4 makes this implementation-defined). Non-BMP wide character
constants are rejected on Windows with a structured C99 §6.4.4.4p11 diagnostic.
MSVC long-double literals use binary64 conversion and constant operations round
to binary64; the existing native x87 bridge still carries values internally. Extended
operations temporarily select 64-bit x87 precision and restore the caller
control word, so Windows worker threads do not silently compute at 53 bits.
MSVC enum types and enumerators use 32-bit int, including truncation of wider
values. MinGW widens enum compatible types to long long; Linux retains the
existing long choices.
Windows stdarg operands are modifiable pointer lvalues (including va-copy's
source, matching Clang); SysV array decay retains existing behavior.

System V aggregate layout uses natural member alignment, tail padding, union maximum size,
and final flexible-array alignment with no elements included in the size. Bit-fields
allocate low-order bits first, may share bytes across differing integer base types,
and do not cross the allocation boundary of their declared base type. Unnamed
bit-fields never increase aggregate alignment: an unnamed zero-width field
advances to its base-type boundary, and in a union a bit-field occupies only the
bytes its width needs (GCC and Clang; the union's alignment rounds its size). Plain-int bit-fields are signed; integer bit-field types beyond the
C99-required int/unsigned-int/bool set are accepted as an implementation-defined
choice following the target ABI. GCC's flexible-array forms (in a union, as a
structure's only member, a flexible structure nested in a structure, and arrays
of flexible structures) keep their layout and are reported through the
`FlexibleArrayExtensions` policy. Supported GNU packed/aligned attributes retain
their layouts; unmodeled vendor attributes make affected layouts unavailable.
A union that qualifies for GNU `transparent_union` records `Tag::transparent`;
a prototyped call whose argument does not have the union type converts it to
the first member it fits, as Clang selects one, and records an assignment
conversion to that member followed by a `TransparentUnion` conversion, which
lowering turns into a union temporary holding the value. The attribute written
elsewhere is ignored with Clang's warnings: on a union specifier that does not
define the union, on a structure or enumeration, on an object, function,
parameter or member, and among the specifiers of a declaration that declares
only a tag.
Windows records use Microsoft's bit-field layout on both MinGW and MSVC,
matching Clang's MinGW default `-mms-bitfields`. A record that names
neither `ms_struct` nor `gcc_struct` takes the layout `-m[no-]ms-bitfields`
gives, or, under the TCC identity, the one `#pragma comment(option, "...")`
sets where its definition ends (`pragma_comment.rs`, carried by token
ordinal as `#pragma pack` is); TCC's Microsoft layout follows TCC's own
algorithm (see `language-standards.md`). Consecutive nonzero fields share
an entire reserved storage unit only when their base-type sizes match and they
fit. A zero-width field affects layout only immediately after a nonzero
bit-field, where it ends that field's whole unit (see "Record layout
references" below). Union bit-fields occupy a full unit without increasing
alignment; zero-width union fields occupy no bytes, except that on MSVC one
after a nonzero bit-field reserves its type's size. The C11 probe in
`tests/fixtures/targets/conformance.c` covers every scalar, ABI aliases, offsets,
mixed-type fields, exhausted units, zero-width fields, compact byte-field
records, and unions against all four Clang targets. Rust tests additionally
verify bit offsets, typedef identities, literal types and UTF-16 surrogate
values directly. `_Generic` now resolves associations in sema (see the atomic section below).
The original target probe also includes **direct Rust type assertions** supplying
bcc's type evidence rather than claiming unmodeled generic assertions passed.
Packed/aligned attributes and translation-ordered pragma packing are retained
layout facts (see the storage and member-place alignment contract below).

Compatibility handles qualifiers, pointer targets, constant vs incomplete array
extents, prototype parameter types/ellipsis and a function type's calling
convention (`FunctionAbi`: the convention and `regparm` the identity's compiler
keeps in the type on the target, measured per spelling into
`catalog::convention_in_type`; `conventions.rs` applies them and merges them
across redeclarations, see `docs/design/calling-conventions.md`), and constructs
composite derived types iteratively, the composite keeping the convention. Unprototyped declarations impose default-promotion stability
when compared to prototypes; old-style definition parameter types are promoted
and checked against visible prototypes. An enumeration's compatible integer type
is implementation-defined (§6.7.2.2p4); this implementation follows GCC and Clang
on x86-64 System V: unsigned int when no member is negative, otherwise int, each
widening to the 64-bit type of the same signedness when a member needs it. The
tag records that type, which fixes its layout, promotion and integer conversions;
an enum/integer composite with exactly that type keeps the nominal enum identity.
Nominal identities distinguish independent enum tags. Enumeration constants
representable as int have type int; wider values are accepted as the C23
extension that GCC and Clang provide, take the type of their value, and are
reported through the extension policy. A set of members that no 64-bit type
holds is diagnosed.

### Storage, natural and member-place alignment

`packing::states` interprets `#pragma pack` once from macro-replaced operands and
output-token ordinals retained by preprocessing. The parser retains the opening
brace ordinal on each record definition; semantic analysis queries that state
and stores `Tag::max_member_alignment`. Record completion owns the resulting
member offsets, allocation units, alignment and size, and ABI projection consumes
those facts. This avoids source-location joins and downstream pragma walks.
The opening state follows bundled Clang even if a directive occurs inside the
body; the changed state still applies to subsequent definitions.

The stack supports reset, numeric caps (0, 1, 2, 4, 8, 16), unnamed/named pushes
and pops, optional pop caps, and `show`. Setting/resetting the cap does not
change saved entries; a named pop removes its matching entry and every entry
above it, and a missing name leaves the stack intact. Malformed forms are
warnings and leave the state unchanged. Empty pops, named pops with an alignment,
unterminated pushes, and `show` use Clang-compatible warnings, independently of
language-extension policy. Includes, `_Pragma` and `__pragma` use the same state.
State construction uses arenas and an explicit stack; each definition performs
a binary search over directive boundaries, rather than replaying the directives.

GNU layout caps explicit member alignment; MSVC ordinary members retain an
explicit higher alignment. Record alignment attributes can still raise the final
alignment. System V value bit-fields under a nonzero cap may cross their natural
allocation boundary and packed union fields occupy their written bits. Zero-width
fields retain the System V natural boundary. Microsoft fields retain complete
declared storage units; active zero-width fields follow the distinct MinGW/MSVC
rules. These are implementation-defined choices under C99 §6.7.2.1p10-12
(printed pp. 102-103; PDF pp. 114-115), checked against all three Clang targets.
See [GCC Structure-Layout Pragmas](https://gcc.gnu.org/onlinedocs/gcc/Structure-Layout-Pragmas.html),
[MSVC pack](https://learn.microsoft.com/en-us/cpp/preprocessor/pack), and
[Clang pragma semantics](https://clang.llvm.org/doxygen/SemaAttr_8cpp_source.html).

`Member::explicit_alignment` alone requests a new System V value-bit-field
boundary. Typedef-inherited alignment affects record alignment without splitting
adjacent fields. MinGW ignores inherited typedef alignment on bit-fields; MSVC
and System V retain it, following bundled Clang. Packed placement and zero-width
boundaries retain their separate target rules. C99 §6.7.2.1p10 (printed p. 102;
PDF p. 114) leaves allocation-unit alignment unspecified; the GNU
[aligned attribute](https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html)
supplies the extension contract.

`Types::storage_alignment` is the retained query for a declaration's storage
requirement, including variable array derivations. `Types::layout` supplies the
same requirement for complete fixed objects; `Types::natural_alignment` ignores
storage overrides through arrays and atomic derivations while preserving record
packing. Variable arrays preserve the same outermost override precedence as fixed
array layout, including GNU typedefs that lower alignment. ABI projection uses
natural/value layout rather than declaration
alignment to classify a value.

Member typing retains `ExpressionInfo::place_alignment` from the containing
place and resolved offset, including nested packed aggregates. Zero-width
bit-fields apply explicit member alignment to the boundary: System V keeps the
natural base-type minimum without raising the record alignment; MinGW honors
explicit boundaries even without a preceding bit-field; MSVC requires a preceding
value bit-field. Packed MSVC value-field placement remains distinct from an
explicit zero-width boundary. These rules are checked against bundled Clang.

Lowering owns allocated storage guarantees and refines them using the retained
member facts. Conversions describe value types and cannot strengthen a backing
place. See [Memory facts](middle-end.md#memory-facts) for the one alignment owner.
C99 6.7.2.1p12, p. 103 (PDF p. 115); C11 6.7.5p6, p. 127 (PDF p. 145);
GNU [aligned/packed attributes](https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html)
and System V AMD64 ABI 3.2.3.

### Record layout references

Record layout is checked against the platform compilers, not only bundled
Clang: MinGW-w64 GCC and Clang for `x86_64-w64-windows-gnu`, Microsoft's
`cl.exe` and Clang for `x86_64-pc-windows-msvc`, and GCC and Clang (WSL) for
Linux. `scripts/layout_fuzz.py` generates random records (scalars, arrays,
bit-fields of every integer type including zero-width and unnamed ones, nested
records, `aligned`/`_Alignas` members, `#pragma pack` and `packed`) and compares
each record's size, alignment, member byte images and bit-field read-back. Its
deterministic programs in `tests/fixtures/layout/` run in the interpreter and
natively (`pipeline::tests::middle_end::record_layout`), and
`semantic_analysis::tests::record_layout` pins the cases below.

- **Zero-width bit-fields (#55).** In Microsoft layout a zero-width field after
  a nonzero one ends that field's allocation unit (C99 §6.7.2.1p11): the next
  member starts after the whole unit, aligned for the zero-width field's type.
  MSVC caps that alignment with `#pragma pack`. MinGW GCC caps it too, and in a
  `packed` record still raises the record's alignment while placing the next
  member without padding. Clang's MinGW layout ignores the pack cap on
  zero-width fields and then lays such packed records out with overlapping
  fields (conformance finding D1), so the MinGW target follows GCC there.
- **MSVC required alignment.** `_Alignas` (or `aligned`) on a member, a typedef's
  alignment, or such a member inside a nested record or array of records is a
  requirement `#pragma pack` cannot lower: the containing record is aligned to
  it and so is every record containing that one (`Tag::required_alignment`).
  A record whose own definition asks for an alignment (`aligned`,
  `__declspec(align)`) requires all of its alignment, even when it asks for
  less than its members need (Clang's `ASTContext::isAlignmentRequired`):
  `struct __declspec(align(4)) F { long long x; }` stays 8-aligned inside a
  `#pragma pack(1)` record. Under Clang's rules a request on a declaration
  of the record before its definition (`struct __declspec(align(4)) F;`)
  counts as one on the definition, the largest winning, on every target;
  GCC ignores attributes on such a declaration. MinGW does not propagate
  the required alignment.
- **System V aligned bit-fields.** Without a pack, a bit-field that would
  straddle a unit of its alignment starts the next unit; otherwise an `aligned`
  request no larger than the pack aligns its start. `#pragma pack` overrides
  `packed` on a bit-field, which keeps its pack-capped declared alignment.

Where the references disagree on MinGW outside zero-width fields, bcc keeps
Clang's layout: GCC aligns unions to their bit-fields' types and does not let
an `aligned` bit-field in a packed record raise the record's alignment, and on
Linux GCC honors `aligned` bit-fields above the pack. The 2026-10-14 run
(seeds 2000-2109, 5,500 records per target) found no record on which bcc
differs from agreeing references. MSVC: all 5,500 match `cl.exe` and Clang.
Linux: 5,435 match both; on 65 GCC and Clang disagree and bcc follows Clang.
MinGW: 4,848 match both; on 238 bcc follows GCC (zero-width fields), on 343
Clang, and 3 mix the two policies; 68 records came after a Clang-built
program crashed on an overlapping layout, and the 3 of those that differ
from GCC were checked by hand to follow Clang's (non-crashing) layout.

## Binding, scope, linkage and recovery

Ordinary identifiers and tags have separate visible maps. An entry remembers its
previous visible binding; each scope owns an undo list. File, function, block,
prototype and implicit selection/iteration scopes are independent of parser scopes.
Bindings retain source occurrences rather than replacing earlier declarations.
Linked redeclarations form composite types only from visible prior declarations
(§6.2.7p4), with a separate translation-unit linkage map checking compatibility
across disjoint lexical scopes. Incompatible occurrences remain inspectable but
do not replace accepted bindings in either lookup map. A
redeclaration whose type is unanalyzed, such as GNU `__typeof__(f) f`, takes
the visible function's kind and keeps its type instead of conflicting with it.

Extern inherits a visible internal/external linkage (§6.2.2p4); a visible automatic
object does not confer linkage. File static is internal; other file objects and
functions are external unless inheriting prior function linkage. Internal/external
mixes are diagnosed (§6.2.2p7). Typedefs, enumerators, members and automatic objects
have no linkage. Objects at file scope, with linkage, or block static have static
duration; parameters/other local objects have automatic duration. Functions and
non-object bindings have no object duration. Such an object declared with
`_Thread_local`, `thread_local` or GNU `__thread` has `Duration::Thread` instead
(C11 §6.2.4p4), the retained fact lowering turns into a thread-local global; its
initializer is constant like a static one (C11 §6.7.9p4), and an inline
definition rejects a modifiable one (C11 §6.7.4p3). The parser rejects thread
storage beside a storage class other than `static`/`extern` (§6.7.1p2);
semantic analysis rejects it on functions (§6.7.1p4) and parameters
(§6.7.6.3p2), on a block-scope object without `static` or `extern`, and on one
declaration of an object but not another (§6.7.1p3). Same-scope no-linkage duplicates are
rejected. A typedef repeated with the same, not variably modified, type is
accepted (C11 §6.7p3); before C11, GNU modes included, it is a C11 extension
under the pedantic policy, as in GCC and Clang.

Recovered declarations/functions retain useful bindings/types but suppress new
semantic diagnostics while their recovered subtree is analyzed. Error roots and
missing expression slots are skipped. A nested list for a tag whose own list is
still open is a redefinition. A rejected definition (redefinition or kind
conflict) keeps the original tag's single completion and walks its list against
a fresh, uninstalled, unanalyzed tag, so the tags and enumerators it declares
remain visible and later uses do not cascade. Later valid declarations
continue. This favors avoiding cascades over diagnosing every constraint inside
repaired syntax; narrower recovery taint is a possible future refinement.

## Staged roadmap

### Stage 1: Types and declarations

Implemented foundations include the type graph, explicit LP64 layout, tag
forward declaration/completion, enums/bit-fields/constant bounds, typedef expansion,
declarator/parameter adjustment, declaration/storage/qualifier/inline constraints,
ordinary/tag scopes, linkage/duration and redeclaration composites, iterative body
declaration discovery and CLI inspection. Syntax specifier-combination validation
remains parser-owned because the parser already preserves a validated multiset.

The integer evaluator implements integer/character constants and enumerators,
unary integer operators, integer binary operators, short-circuit logical and
conditional evaluation, integer casts and sizeof/alignof of modeled type names.
It carries widths/signedness, promotes small integers, diagnoses exceptional/overflow
operations and reports enumerators outside int through the extension policy.
Positive constant array bounds
use the same evaluator; runtime bounds at file scope/with linkage are rejected,
as are variably modified members (§6.7.2.1p8, §6.7.5.2p2) and `[*]` outside a
prototype that is not a definition (§6.7.5.2p4). Under GCC's identity a
block-scope record may have variably modified members, as in GCC; one with a
member of variable size completes with a run-time `VariableRecord` layout
instead of a constant one (`middle-end.md`, "GNU records with members of
variable size"). Arrays and records larger than
PTRDIFF_MAX bytes exceed this implementation's object-size limit and are rejected
without dropping members.

Old-style definition parameter declarations are adjusted and promoted before
comparison with visible prototypes, and their completed signatures survive later
unprototyped declarations. Conditional ICE arms use their common integer type
without evaluating an unselected arm. Immediate floating-to-integer casts support
float, double and native long double, including parenthesized immediate constants.
Where an integer constant expression is required (enumerators, bit-field widths,
case labels, static assertions), signed overflow and exceptional evaluation
produce one primary diagnostic before dependent checks. An array bound with such
an operation is not an integer constant expression, so it declares a variable
length array (§6.7.5.2p4); file-scope, linked and static arrays then report the
variably modified type. As in GCC, a left shift of a nonnegative signed value
into (not past) the sign bit folds to its two's-complement result and is reported
through the `SignBitShifts` extension policy. Signed right shift is arithmetic;
narrowing integer casts use two's-complement truncation, following the selected
target.

Stage-1 boundaries, with their current disposition:

- Stage 2 types sizeof/alignof expression operands and evaluates their modeled
  constant sizes. VLA sizes remain runtime expressions.
- Extension-derived types, decimal types and layout-changing extensions
  are unanalyzed; C23 enumerations with a fixed underlying type are
  modeled (`enumerations.rs`). MSVC `__int8`,
  `__int16`, `__int32` and `__int64` are not: as in Clang, they are `char`,
  `short`, `int` and `long long`, and `signed` or `unsigned` selects that
  variant. Only alignment
  specifiers, MSVC pointer-size modifiers and
  attributes naming `align`, `packed`, `mode` or `ext_vector_type`
  (and non-vector `aligned`) make that one declaration's type unavailable; other
  attributes and the calling conventions that x86-64 ignores leave it intact. A
  tag's layout becomes unavailable only when its own definition or one of its
  members carries such an extension, never from a use site. C23-specific redeclaration/value rules beyond repeated typedefs
  are not fully modeled.
- Stage 2 implements initializer conversions, inferred array extents, and object
  completeness after an initializer. Parameter completeness in a
  function definition, named-parameter requirements and identifier-list definition
  constraints are now checked by Stage 3.
- Stage 3 implements label constraints, for-init declaration constraints, inline
  body restrictions and translation-unit completion of tentative definitions.

Unanalyzed types suppress dependent compatibility/layout diagnostics, including
member access through `.` or through a pointer to an unanalyzed type. Unsupported
constant-expression forms similarly suppress dependent enum/VLA diagnostics rather
than calling a valid unsupported constant a runtime bound. This is deliberately
conservative, and is not evidence that those expressions have been validated.

GNU size/alignment queries on void and function types use the one-byte GCC convention;
strict ISO modes retain the constraint diagnostics. Stage 2 evaluates supported
static assertions. Generic-selection and count operands remain structurally walked.

### Stage 2: Expressions and initializers

#### Retained expressions and conversions

`SemanticTranslationUnit.expressions` is an arena vector of `ExpressionInfo`
records. Each record borrows its immutable syntax expression and retains its type,
value category, resolved binding where applicable, bit-field width, address
eligibility, integer/floating constant value and constant-expression class.
The analyzer's scratch map from syntax identity to vector index gives expected
O(1) operand lookup. When analysis ends, the map is copied at its final size
into the translation-unit arena, so lowering looks a node up with
`SemanticTranslationUnit::expression_index` or `expression_info` in expected
O(1). The vector keeps deterministic order for inspection and iteration; the
map is used only for lookup, so host addresses never reach output.

Value categories distinguish lvalues, their modifiable subset, function
designators and rvalues (§6.3.2.1p1, printed p. 46, PDF p. 58). Const aggregate
members, including array elements, prevent modification; bit-fields retain enough
information for promotion and address/sizeof constraints. Parentheses preserve
the underlying category. Ordinary identifiers resolve through the declaration
binding model. A function's `__func__` is modeled as a static const character array;
`__FUNCTION__` names the same object and `__PRETTY_FUNCTION__` a second one holding the signature.
Calls to undeclared names are accepted only in C89/C95 and GNU modes, using
shared removed-feature policy. Known standard library names receive the complete
prototype from the existing 24-entry library-alias table, with target `size_t`,
const input pointees and ellipsis. They also warn once per implicit binding,
naming the function and type, as bundled Clang does. Other names keep the
unprototyped int-returning type. Explicit declarations keep their written types;
this path neither replaces them nor adds builtin folding or attributes. Strict
C99 and later diagnose undeclared identifiers. This compatibility extension
avoids mismatched calls under C99 §6.5.2.2p6,p9 (pp. 71-72; PDF pp. 83-84);
§7.1.4p2 (p. 167; PDF p. 179) permits library declarations without headers.
The C89 implicit declaration rule remains §3.3.2.2 (p. 41; PDF p. 55). Undeclared reserved `__builtin_*` names are GCC
builtins in every mode: they are bound as opaque functions without a
diagnostic, and calls to them have unknown results, except that
`__builtin_constant_p` uses the shared Clang-like query evaluator: arithmetic
constants, string starts and supported constant aggregate elements can fold;
unknown queries emit zero. This value also drives static initializer data and
runtime lowering.

In GNU modes, as in GCC, an arithmetic constant that is not an integer constant
expression (§6.6p6) is folded where an integer constant expression is required
and reported through the `ConstantFolding` extension policy. This includes the
classic `offsetof` macro: the address of a member or element reached from an
integer-valued pointer constant carries that integer plus the byte offset, and
converting it to an integer type yields an arithmetic constant. Reading a
static-duration, const, non-volatile integer object with a constant initializer
also folds to that value. Absolute pointer-to-integer casts and address
differences retain a separate non-ICE marker in every language mode, matching
Clang's additional constant forms (§6.6p10). File-scope arrays, static local
arrays, members and compound literals fold these bounds with
`-Wgnu-folding-constant`; automatic local arrays and other abstract type names
retain VLA bounds. Consequently a sizeof of such a type name is runtime-valued
and cannot size a file-scope array. Integer casts preserve the non-ICE marker,
including narrowing and `_Bool` conversions. Function declarations retain
variably modified return bounds and reject them under §6.7.5.2p2.
Switch cases retain the same folded values that ICE evaluation accepted,
including their dispatch edges. Other folded arithmetic in strict modes keeps
the integer-constant-expression constraint.

`conversions` retains the syntax expression, destination type and conversion
kind: lvalue conversion, array/function decay, arithmetic conversion, assignment
conversion or default argument promotion (§6.3, pp. 42-49, PDF pp. 54-61).
A stable counting sort at the end of analysis groups the records by expression
ordinal, so `conversions_of(index)` and `expression_conversions(node)` return
one contiguous run in application order. Records whose operand has no retained
result, which only recovered syntax produces, follow the last run.
Truth-value contexts record no conversion beyond lvalue conversion or decay:
the operands of `!`, `&&` and `||` and controlling expressions keep their own
type, and lowering compares them with zero (§6.5.3.3p5, printed p. 79, PDF
p. 91).
These are contextual operations, separate from the expression's original category;
sizeof and unary address operands therefore keep their unconverted identities.
Compound assignments also retain their arithmetic/pointer operation type before
the final conversion to the left operand's type. The backend must evaluate that
left operand once (§6.5.16.2p3, p. 93, PDF p. 105).

Integer promotions preserve enum and bit-field rules. Usual arithmetic conversions
use `ExpressionInfo::promotion_width`, separately from the `bit_field` designation
used by address/size constraints. Comma forwards the right operand's width;
simple/compound assignment and prefix updates forward the left/updated operand's
width. Parentheses and designation-preserving selections retain it. Conditional
arithmetic results use the already-promoted common type. Casts and postfix updates
have ordinary declared-type results, matching Clang. `sizeof` and `_Generic`
therefore observe their standard unpromoted types and designation constraints.
Narrow extended integer bit-fields also follow Clang's width-based promotion.
This compatibility choice implements C99 §6.3.1.1p2 (printed pp. 42-43; PDF
pp. 54-55) for value-producing wrappers, where GCC and Clang preserve the field's
promotion behavior. All arithmetic/comparison/default-argument consumers use the
same promotion helper; constant folding and lowering consume its retained operand
conversions. No downstream expression walk re-infers the width. Arithmetic types
preserve integer rank even where LP64 long and long long have equal widths, and
preserve real/complex component precision. Assignment conversion checks immediate
pointed-to qualifier inclusion and exact compatibility at deeper pointer levels;
it supports object/void pointers, null pointer constants and pointer-to-bool.
Function prototypes enforce argument count and assignment-compatible arguments;
unprototyped and variadic arguments receive default promotions. Core unary,
postfix, binary, conditional, assignment, comma, cast and compound-literal
constraints use the same helpers (§6.5, pp. 69-94, PDF pp. 81-106).

Issue #46 (2026-10-14) adds Clang 23 pointer constraint classification in
`expressions/pointers.rs`. `assignment_conversion` first checks the standard
constraint and then classifies its violation once; assignment, initialization,
ordinary prototype arguments and return share that adapter. Intrinsic-specific
contracts retain strict `assignment_compatible`. Configuration diagnostic policy
selects warning/error/suppression with Clang group names, defaults and parent
group controls. Warnings retain ordinary conversion records and do not increment
semantic error counters or taint initializer recovery. Errors block lowering.
The qualifier classifier walks pointer/array derivations iteratively and does
not weaken unrelated terminal types, function signatures or array bounds.
The default/severity table and flag semantics are in `language-standards.md`.
Global `-Werror` is also applied to existing diagnostics from every phase at the
shared rendering/counting seam, so error counting blocks lowering before output.
This changes no call/designation/tail/member facts or downstream lowering.

Expression completion runs on the existing explicit work stack after children
and type names. Failed operands yield `Unknown` and suppress dependent diagnostics.
Recovery taint and unmodeled extension owners likewise yield unknown results;
walking their children is not a claim that their extension semantics were checked.
Each completed record retains a field table (`Tag::fields`) that resolves every
name in its member namespace, including names contributed by anonymous members,
to the member path, the qualifiers of the anonymous members on that path and the
byte/bit offset from the record's start. Member access and designators use it
through a scratch index with expected O(1) lookup; const-member queries cache
explicit postorder results rather than rescanning aggregate trees for every use.
`MemberFacts` retains the owning tag, field index, qualified access type,
guaranteed place alignment and bit-field width. `member_facts` and
`selected_field` use the normalized designation and expression indices;
neither query peels wrappers or recovers the owning record from base syntax.
Parentheses, `__extension__`, generic and choose-expr selections preserve the
member identity. The former relative field index in `ExpressionInfo` is deleted.

#### Constant expressions

Typed expression folding shares `integer.rs` arithmetic with the Stage-1 ICE
evaluator. Eligibility remains separate from a folded value: arbitrary folded
integer expressions are not automatically ICEs (§6.6p6, p. 95, PDF p. 107).
ICE validation covers enumerators, bounds, bit-fields, designators, case labels
and supported static assertions. Case expressions retain evaluated values;
duplicate case checking and conversion to the switch type belong to Stage 3.
Unevaluated sizeof operands and unselected logical/conditional arms follow the
§6.6p3 exceptions. Strict ICE floating operands require immediate integer casts.

Arithmetic constant expressions and address constants govern static-duration
initializers (§6.6p7-9, pp. 95-96, PDF pp. 107-108; §6.7.8p4, p. 125, PDF p. 137).
A thread-local object's address is not an address constant (C11 §6.6p9).
Addresses track static storage/function/string/compound-literal designations,
including members, subscripts, casts and integer offsets, without reading stored
object values. This is constant eligibility, not backend relocation lowering:
syntax, binding identity and retained conversions preserve the operands needed
to lower a symbol plus offset. As §6.6p10 permits and GCC does, the difference
of two addresses within one object (the same binding, identical string
literals, or integer-valued pointer constants) folds to an arithmetic
constant. Scalar initializers additionally apply assignment
conversion. Automatic aggregate copies may use compatible record expressions.

Finite floating arithmetic uses the existing padding-free native `LongDouble`
carrier, with a small C bridge for arithmetic, comparison and rounding. The
configured GNU x86-64 host's x87 representation carries extended values;
MSVC target values convert and round in binary64. Precision control is explicit
inside the native bridge, including on Windows worker threads.
Operands round to the common component type before arithmetic/comparison, and
results round to the expression type. Integer arithmetic uses checked signed
128-bit operations and modular unsigned 128-bit operations; the linker retains
the late compiler-builtin division objects before LTO.
Exceptional constant evaluation produces one primary diagnostic.

C23 named constants (`named_constants.rs`) extend both evaluators. A
`constexpr` object's binding, once `Work::InitializeDone` has checked its
initializer, maps to that initializer (`Analyzer::named_objects`, shared by
redeclarations), and an identifier naming it, a `.` member of a structure
or union constant and a `constexpr` compound literal record the
`ConstantPlace` they designate: an initializer, a byte offset into the
object it initializes and, for a bit-field member, its bits from there.
`Analyzer::read_named_constant` records each place past the copies of
whole structures and unions that give it its value, so a chain of copies
costs one step per copy, and gives a scalar place the value the
initializer's plan stores there, a bit-field's truncated to its width,
following the copies nested inside it; an integer one is an ICE
operand, as is a cast of a floating one under GCC's identity
(`valid_ice_operands` and `evaluate` take the recorded value). The places
are retained (`SemanticTranslationUnit::named_constant`), so lowering
copies a structure constant into a static object from its initializer's
bytes. `language-standards.md` ("C23 `constexpr` objects") lists the
constraints and each identity's choices.

#### Initializer current objects

`initializers.rs` implements §6.7.8p17-22 (pp. 126-128, PDF pp. 138-140) with
explicit list/value continuations and immutable arena cursor paths. Each cursor
identifies an array element or named record member and its containing cursor;
brace elision descends and subsequent elements advance or unwind that path.
Designators reset the current path relative to the containing brace pair.
Unions initialize one selected member; unnamed bit-fields do not consume
ordinary initializer positions. As a GNU extension (`FlexibleArrayInitializers`),
a static object's own list may give its flexible array member elements: the
binding records a `FlexibleArray` (`SemanticTranslationUnit::flexible_array`)
with the member's completed array type, where the member begins and where the
bytes the plan writes end, and its storage size (`flexible_object_size`), the
larger of the object's size and the completed member's end, while its type and
`sizeof` stay the object's. A later list or string for the whole member
overrides the earlier ones (§6.7.8p19), so the object ends with the last one's
extent as in Clang; an element brace elision reaches replaces only that
element. Under the GCC identity a designator may also lead into the member
of a static object's own list (`{ .a = 1, .b[2] = 'a' }`, gcc.dg's
`pr56078`), and the element extends the member as one of the member's own
list would; Clang refuses such a designator ("designator into flexible array
member subobject"), as both compilers do in an automatic object or a nested
structure, and so does bcc there. An empty list may initialize any flexible array member, as in Clang;
any other initializer of one, in an automatic object, a compound literal or a
nested structure, is an error, with one exception under the GCC identity: a
string literal, with or without the braces §6.7.8p14 allows around it, may
initialize the member of a structure nested in a static object
(`union { struct A a; char b[40]; } u = { { 1, "text" } };`,
gcc.c-torture's `pr28865`), with or without the inner braces and through a
designator. GCC's C front end refuses there only a structure held by an
array and a brace-enclosed list of elements ("initialization of flexible
array member in a nested context") and writes the string where the member
begins. Both conditions are judged on the path the initializer took to the
structure, which each cursor's container carries as `trailing` (nothing of
the object follows it: reached through last members and union members only,
never an array's element); the object's type is not searched, so a union
member the initializer did not select neither vouches for the one it did nor
costs anything. Clang refuses each of these, as bcc does under its identity.

The extent is not counted while the checker walks: the plan builder only
notes, in operation order, each operation that replaces a subobject ending
the object, each list or string for a whole flexible array member, and each
element stored into one, and `initializers/plan/flexible.rs` reads the
member off the finished plan (`Analyzer::resolve_flexible`). A brace pair
or a whole-structure copy at such a subobject, and the selection of another
member of a union there, replace the member with the subobject that holds it
(§6.7.8p17 and p19), bytes past the subobject's own size included; a list or
string for the member replaces the earlier ones. The destination of a
replaced list or string becomes an array of no elements, so that it stores
nothing for any reader of the plan, and the one that holds at the end gets
its extent. `{ .a = { 1, "abcdef" }, .n = 2 }` therefore leaves a union of
`a` and `n` its own four bytes, `{ .a = { 1, "abcdef" }, .a = { 2 } }` leaves
no string, and `{ .a = { 1, "abcdef" }, .b = { 2, { 3, "x" } } }` ends with
`"x"` where `b.a`'s member begins. Lowering writes the initializer into a
buffer of the written extent and cuts it to the storage size, which matters
only for elements a later list of the object's own member replaced.

bcc differs from GCC here in two ways, both deliberate. It requires that no
member follow the structure in the object, since GCC writes the string over
what follows. And its storage size, hence the symbol's, covers the string:
the union's own size in `pr28865`, more where the string runs past the
object, where GCC emits the bytes but leaves the symbol's size at `sizeof`
(and allocates none of them when the object's image is all zero, as for an
empty string in an otherwise zero object).
A designator naming the member takes only a brace-enclosed list or a
string literal ("flexible array requires brace-enclosed initializer"), and a
designator into its elements is an error at that designator ("designator into
flexible array member subobject"), both with Clang's note at the member.
`initializers/overrides.rs` records which subobjects each initializer has
written and reports Clang's `-Winitializer-overrides` warnings (group
`initializer-overrides`): a replaced subobject at the new initializer, a write
inside a subobject an expression initialized whole at the designator that
enters it (for every such write), and a replaced union member at the element,
each noting the earlier initializer. Elements of a GNU range share their
initializer's history; a range of more than 65,536 elements records only its
last element. Excess elements,
incompatible scalar values and invalid designators have structured diagnostics.
Narrow/wide strings initialize their matching character arrays, with optional
braces and the permitted omitted terminator in an exactly sized array.

#### Initializer placement plans

**M8 is complete.** The same traversal emits the placement it accepts:
`facts/initializer_plans.rs` retains one `InitializerPlan` per accepted
initializer of an object definition, automatic declaration or compound
literal, keyed by the initializer's syntax identity
(`SemanticTranslationUnit::initializers.plan`); `initializers/plan.rs` builds
it while the checker's cursors move. Each cursor carries its container's
absolute offset, accumulated qualifiers and enclosing unions, so no layout is
searched again. A plan lists, in source order:

- `Zero` for each brace pair around an aggregate, with the exclusive index
  where its list ends (omitted bytes are zero, §6.7.8p21, and the pair
  replaces earlier writes, §6.7.8p19);
- `Select` whenever an element enters a union member (designated, positional
  or by brace elision), with the scope of the list containing the element;
- `Store` (scalar, with its bit range), `Copy` (a whole structure or union,
  §6.7.8p13, with the union types that contain it) and `String`;
- `Repeat { count, stride, length }` for a GNU range designator, one per range
  in a designation, over the operations of its element stored at the range's
  first element; operations before the range step (selections of containing
  unions) stay outside, so nested ranges repeat inside each other;
- `EmptyScalar` for `{}` around a scalar and `Unmodeled` where brace elision
  descends into a vector or an unanalyzable type, which lowering refuses.

Values are `InitValueId`s of the initializer occurrence; a value inside a
repeat with more than one element is marked `repeated`, so it is evaluated
once. A root array of unknown size gets its completed type when the checker
finishes, and each list or string for a flexible array member the extent
`resolve_flexible` reads off the finished plan ("Initializer current
objects"): none for one a later initializer replaced. Another flexible array
member's empty list stores nothing. Rejected
or unmodeled initializers retain no plan. A plan's size follows the written
initializer and its designators, never an array's extent or a range's length
(lowering copies a range's first element into the rest where it can; see
`middle-end.md`);
`tests/initializer_plans.rs` pins plan shapes and counts the producer's work
(`review_steps[3]`) for deep, sparse and overlapping-range initializers. See
the [M8 receipt](docs/research/semantic-facts-m8.md).

An incomplete outer array records the greatest initialized top-level index and
completes its canonical type before following expressions resolve its binding
(§6.7.8p22). This includes nested designators and brace elision. Recovered or
unmodeled range initialization yields an unknown completed result rather than
a fabricated extent or a dependent incomplete-object error.

Statement expression sites, return operands and loop iteration/initialization
expressions are typed. Selection/iteration conditions require scalar type and
switch operands require integer type (§6.8.4-§6.8.5, pp. 133-137, PDF pp. 145-149).
Stage 3 reuses assignment compatibility and retains assignment conversions for
return expressions.

#### Boundaries carried forward

- Stage 3 implements return conversions, labels/gotos, case dispatch,
  function-definition parameter rules, inline-body restrictions and
  tentative-definition completion.
- Later work removed most of this stage's conservative unknowns:
  statement-expression results ("Retained control and lifetime facts"),
  union casts and range designators ("2026-10-13: Torture representation
  types and constant forms"), GNU `void *` arithmetic ("Labels as values
  (2026-10-14)") and the builtin families ("Retained builtin contracts and
  checked instances"). A type built from an extension that analysis does not
  model stays a conservative unknown, which lowering refuses by name
  (`UnmodeledType` in `semantic_analysis/types.rs`): decimal floating types,
  MSVC pointer modifiers,
  `ext_vector_type` vectors, and a `_BitInt` whose width could not be
  checked.
- Floating constants follow the IEC 60559 arithmetic of Annex F, as GCC and
  Clang do on this target: overflow and division by zero give infinities or
  NaNs, negation keeps the sign of zero, and a NaN compares unordered. These
  are valid arithmetic constants; only converting a nonfinite value to an
  integer type is diagnosed. The software floating library
  (`float_parsing/soft.rs`) folds every constant on every host, x87 extended
  precision included. Complex multiplication and division compute as libgcc's
  `__mul?c3` and `__div?c3` do, at the common real precision, including their
  recovery of huge/tiny values and infinities, and keep the NaN the compiled
  routines keep where two NaN operands meet. Mixed real/complex expressions
  preserve their operand domains. Full Annex G conformance and floating
  exception flags are not modeled.
- Initializer traversal validates and completes types and, since M8, retains
  the placement it accepts ("Initializer placement plans"). Materializing
  object bytes, implicit zeros included, is lowering's work.

### Stage 3: Statements and functions

#### Function derivation and body bindings

`functions.rs` identifies the first derivation outward from the identifier,
walking grouping and pointer/suffix constructors iteratively. A definition must
specify its own function derivation rather than obtain a function type solely
from a typedef (§6.9.1p2, printed p. 141, PDF p. 153). Parameter lookup uses the
immutable defining suffix's syntax identity. It does not use the enclosing
declarator's provenance, which may describe several different function suffixes.
Thus `int (*fp(int a))(int b)` binds `a` in its body, and a grouped
`int (g(int a))` retains the same binding and redeclaration rules as `g`.
K&R signature comparison uses that identical suffix and labels the previous
declaration on a mismatch.

`SemanticTranslationUnit.functions` retains one `FunctionRecord` per function
definition in traversal order, nested GNU definitions and recovered ones
included: the `FunctionDefinition` syntax, its binding, its result type, its
function scope and the body bindings of its parameters in declarator order (the
identifier list for an old-style definition). Unnamed parameters and repeated
names have no binding; a lone `void` has no entry. An old-style parameter's
binding keeps its declared type while the binding of the function holds the
composite type with promoted parameter types, so lowering converts each
argument on entry (§6.9.1p10, printed p. 142, PDF p. 154).

The record retains original parameter types, source-ordered parameter-site typeof
and new-bound actions, and prototype/body parameter binding pairs when replaying
the definition's prototype scope. Runtime bounds use those prototype bindings;
lowering aliases them to the initialized body parameters in work proportional
to the definition's parameters. The 10,000-function regression bounds alias
visits directly, independently of machine speed and unrelated bindings.

Prototype definitions require named, complete adjusted parameters, with the sole
unnamed `void` exception (§6.9.1p5 and §6.7.5.3p4, printed pp. 141 and 118,
PDF pp. 153 and 130). C23 permits unnamed parameters. Earlier-mode pedantic
diagnostics already emitted by the parser are not duplicated by sema; sema
enforces the missing-name constraint when that parser policy is silent, including
typedef spellings that the parser cannot resolve. `[*]` is excluded from definition
parameters while nested function prototypes retain prototype scope. Definitions
check storage classes, complete return object types and declaration-list
consistency. Missing K&R declarations bind `int` before the body, reported under
`-Wimplicit-int` with the identity's severity (silent in C89, an error from C99 for
GCC 14 and Clang). This prevents accidental lookup of a same-named global.

`__func__` is a function-entry binding for a static const character array,
including before its first use (§6.4.2.2p1, printed p. 52, PDF p. 64). Its
retained synthesized definition records the function-name string. Inner blocks
may shadow it; the function's outer block may not redefine it. GCC's
`__FUNCTION__` and `__PRETTY_FUNCTION__` are not declared at entry: lookup that
finds no declaration resolves them (`predefined.rs`), `__FUNCTION__` to the
`__func__` object and `__PRETTY_FUNCTION__` to an object made at its first use
in the function, holding the signature as Clang prints it in C, with typedef
names as written. The object is installed in the function scope, so later uses
find it without another build. Outside any function all three warn at each use
and share one file-scope object (an empty string, or `top level`). A
function or external object named `main` follows its compiler's rules
(`main_function.rs`): GCC's `-Wmain`, off until `-Wall` or `-Wpedantic`, reads
a definition's signature, and Clang reads every declaration, with default
warnings under `-Wmain` and `-Wmain-return-type` and errors for wrong parameter
types, too many parameters and, in a strict mode, the return type. Neither says
anything about `int main(int, char **, char **)` or a `const` argument array.
TCC checks nothing, and `cl`'s rules are not modeled. With
`-ffreestanding` the startup function is implementation-defined (§5.1.2.1p1),
so only an explicit GCC `-Wmain` checks it. GNU nested
definitions have lexical bindings and no translation-unit linkage; their
statement/return state is independent of the enclosing function.

#### Statements and jump scope

`statements.rs` composes continuations with the existing work stack. It checks
scalar conditions, integer switch conditions and promotions, expression
statements, loop/switch placement of `break` and `continue`, and for-init object
and storage constraints (§6.8, printed pp. 131-139, PDF pp. 143-151). Returns
use Stage 2 assignment compatibility and retain conversion to the unqualified
result type (§6.8.6.4p3, printed p. 139, PDF p. 151). Missing values in non-void
functions are errors in strict C99 and later, warnings in C89/C95 and GNU modes.
Returning a void expression from a void function uses GNU extension policy;
other expressions in void returns violate the constraint.

Each associated selection/iteration substatement has its own block scope,
whether it is a compound or a single expression (§6.8.4p3 and §6.8.5p5, printed
pp. 133 and 135, PDF pp. 145 and 147). Enum/tag declarations in a then-body
therefore cannot leak into an else-body or a do-while condition. These scope
continuations use the same explicit work stack as expression typing.

Each function has a separate label map. GNU `__label__` declarations install
lexically scoped label identities, also available to nested functions. Label
addresses count as references and make their label a possible computed-goto
target (see [Labels as values](#labels-as-values-2026-10-14)).
Duplicate labels are diagnosed immediately, and unresolved references after
the translation unit has been walked. The parser retains ownership of the
duplicate-default diagnostic, so it is emitted once. Case/default placement
and case ICE requirements are checked semantically. Case values are converted
to the promoted control type; GNU inclusive ranges use the same conversion.
Every case label is retained, including an empty GNU range for fallthrough. Only
nonempty intervals receive dispatch transitions and enter the sorted case index.
Duplicate values and overlaps
are checked in O(n log n), and empty converted ranges produce a warning.

C2y named `break` and `continue` (N3355, `statements/named_jumps.rs`) resolve
by name against the labels that name an enclosing iteration or `switch`
statement. Each label naming one is noted as the walk meets it (a chain of
labels is remembered once, so a long chain stays linear); the name is in force
from the statement's body to its end, so a header jump finds it noted but not
in force. A resolved jump is the same `LoopBreak`, `LoopContinue` or
`SwitchBreak` fact a plain jump records, which the later analyses and lowering
read; `Analyzer::named_jump_target` answers which statement it names. See
`language-standards.md` for the GCC and Clang differences.

#### Retained control and lifetime facts

Semantic analysis owns one execution-region tree per function, separate from
lexical name visibility. `FunctionRecord::control` identifies its function/root;
`SemanticTranslationUnit::control` retains typed region, statement, label, jump,
loop and switch identities. Regions distinguish lexical scopes, variably modified
declarations and GNU statement expressions. Each region records its lexical owner,
parent, function, provenance and preorder/subtree interval. VM typedefs and pointers
protect entry without allocating storage; automatic VLA objects additionally carry
cleanup obligations. Nearest VM, statement-expression and cleanup links are retained.

The ordinary semantic work stack produces these facts while visiting signatures,
bodies and all expression contexts: evaluated typeof operands and array bounds,
runtime sizeof, initializers, conditions, arguments and nested statement expressions.
There is no second syntax walk. Definition parameter expressions use their function's
root during signature analysis. Nested definitions have independent roots. Loop and
switch contexts apply only to their bodies; header jumps resolve to an enclosing
body context, and invalid header jumps retain the existing diagnostics.

Resolved labels carry identity and definition points. Goto, break, continue and
return facts record source, resolved destination and compact left/entered region
runs. Statements record normal-exit transitions. Switch records retain the promoted
control type, source-ordered cases, inclusive converted endpoints, sorted case
indices, default and no-match transitions. Cases are sorted once for overlap checks;
lowering consumes those endpoints without converting them again.

After traversal, iterative heavy-light indexing takes O(R) work/storage. Each
transition/LCA and first-entered-VM query takes O(log R), with no ancestor scan
per query and no recursion. Preorder containment checks are O(1). Forward labels
resolve before goto diagnostics. Switch diagnostics retain their discovery order;
their secondary VM labels are finalized to the outermost entered declaration.
Entering statement expressions or VM scope reads this same graph, preserving text,
order and secondary labels. A GNU nonlocal jump, a `goto` from a
nested function to a label that a function around it declares with
`__label__` (an ordinary label stays scoped to its own function), is lowered
on the Linux targets and refused on the Windows and WebAssembly ones (`middle-end.md`,
"GNU nested functions"). A computed goto is a
jump to `ControlTarget::IndirectGoto(function)` with an empty transition.

GNU statement-expression tails consume their expression statement's converted
value: arrays/functions decay, lvalues become values and bit-field identity does
not escape. Empty blocks and other endings yield void. Aggregate results are copied
before an exit releases VLA storage. Internal jumps preserve enclosing lifetimes;
outward jumps release only the regions they leave. C99 §6.2.4p6, p. 32 (PDF p. 44),
§6.8.4.2p2, p. 134 (PDF p. 146), §6.8.6.1p1, p. 137 (PDF p. 149),
§6.8.6.2p1/§6.8.6.3p1, p. 138 (PDF p. 150); GNU extension:
[GCC Statement Exprs](https://gcc.gnu.org/onlinedocs/gcc/Statement-Exprs.html).

Deep generated inputs count construction and query work rather than elapsed time.
The M1 [validation receipt](docs/research/semantic-facts-m1.md) records retained
bytes, native oracle limits and fresh matched corpus evidence. Superseded control
and effect chronology is [archived](docs/research/semantic-control-pre-m1-history.md).

#### Translation-unit definitions

Declaration occurrences remain distinct from entity definition state. Linked
entities accumulate definitions, tentative declarations, their latest composite
type and file-scope inline/extern status (§6.9-§6.9.2, printed pp. 140-143,
PDF pp. 152-155). Repeated definitions are rejected. At translation-unit end,
tentative definitions without explicit definitions become zero-initialized
definitions. Incomplete external arrays become one-element arrays with a warning;
incomplete internal tentative types are rejected at their declaration. Other
uncompleted tentative object types are rejected at translation-unit end.

`SemanticTranslationUnit.definitions` retains deterministic binding-index order
for explicit objects/functions, inline-only bodies, completed tentative objects
and implicit function-name arrays. The existing inspection schema is retained;
implicit `__func__` and `__PRETTY_FUNCTION__` bindings appear through its ordinary
binding output. No
statement inspection format was added. Earlier source occurrences and expression
types retain their point-of-use types; synthesized tentative definitions identify
the final composite binding needed by lowering.

Internal-linkage expression uses require a definition, except operands of
constant `sizeof` results (§6.9p3, printed p. 140, PDF p. 152). Persistent
sizeof contexts are resolved after typing, so runtime VLA-size uses still count.
Used undefined static functions are errors; unused undefined declarations warn.
Resolved entity uses are retained in `SemanticTranslationUnit.references` with
their owning function definition or object initializer. Parameter type-site
uses belong to the function whose entry executes them, even before its binding
is installed. The producer excludes constant `sizeof`, `alignof` and
non-VM `typeof` operands after typing, using retained typeof execution facts;
linked redeclarations keep their binding identities. Each reference also
records whether Clang's code generation at `-O0` skips the code it appears in
(`dead`), which approximates Clang's insertion state rather than run-time
reachability: a skipped reference creates no LLVM value, so it ranks no
`always_inline` function in Clang's creation order and selects no DLL import,
and entity reachability instead reads whether lowering omits the reference.
Static initializer references remain live after jumps when the declaration is
emitted. Code is skipped in the arm a constant
condition does not take, in a generic selection's controlling operand and
unselected associations, after a jump or a loop without an exit, and until a
label. One evaluator stands for Clang's `ConstantFoldsToSimpleInteger` in
every condition the flag folds (`if`, `switch`, scalar `?:`, `&&`, `||`), which
must have an integer or enumerated type, as `EvaluateAsInt` requires: an
integer constant, a comma whose left operand evaluates, a statement expression
of side-effect-free expression statements, a `const` non-volatile object that
is not weak with a constant initializer (converted to its type; the address of
an automatic, thread-local or `dllimport` object is no constant there, nor a
`?:` operand Clang selects), a scalar inside such an array or
structure whose initializer evaluates (read from its initializer plan), an
element of a string literal, the address of a non-weak object or function
(compared within one object in bytes, and distinct from a string literal
unless one may be one past its end while the other is at its start, or the
object is an array of unknown or zero size, as Clang's evaluator refuses),
`__builtin_expect`, `__builtin_strlen`, `__builtin_abs`, the count bit builtins
and byte swaps, and `__builtin_constant_p` as Clang's evaluator computes
them (1 only for an arithmetic operand that folds or a pointer to a literal's
first element) (a volatile read, also through `*`, `[]`, `.` or `->`, is a side effect),
but no call, assignment, volatile or other object read, and no condition
holding a label. Semantic analysis's own constant is trusted except around
`__builtin_constant_p` and weak entities, whose GNU-mode fold Clang's
evaluator does not make, and floating arithmetic with a NaN result, which it
refuses as undefined; a `sizeof`, `alignof` or `_Countof` operand does not
count, as only its type is read. An entity is weak for a body when `#pragma
weak` names it or a declaration, at file or block scope and before any
definition of the entity, writes `weak` or `weak_import`: before the end of
the body for a function Clang emits at its definition (a used, constructor
or destructor body, or a nondiscardable external definition under the
inline rules and declarations seen so far), and anywhere in the unit for
a deferred body. The pragmas and the ends of the
external declarations are compared by output-token ordinal. The evaluator
recurses through operands and object initializers, so it follows them at
most 64 levels deep, which an unoptimized build runs within a 1 MiB stack;
deeper conditions are left unfolded, emitted as without the evaluator, and
`noreturn` types are followed as far. Loops instead test the value IR emission produces. Two forms
take more than the statement walk (`emission/`). A `switch` whose
controlling expression folds emits only the statements Clang's
`CollectStatementsForCase` gathers from the matching case, else `default`
(§6.8.4.2p4-5, printed p. 134, PDF p. 146). Analysis still runs in source
order: the body is analyzed as unfolded until a label is selected, which then
marks the references recorded since the body began as skipped and the object
definitions and statement facts there as elided, except the blocks and case
labels leading to the selected label and statements holding an ordinary
label; a `default` is
selected tentatively only when collection from every later case succeeds.
A later matching case replaces it and elides the default region too.
Otherwise, or past 64 later labels, the switch stays unfolded, which may
retain more code than Clang. A retained generated-control fact directs
lowering straight to the chosen label when collection succeeded, so unselected
case labels, also those after the selected `break`, are never lowered; only a
tentative `default` keeps the case labels after its `break`, since a later case
may still replace it. An `if` with an elided arm lowers only its selected arm.
Under GCC's rules (GCC, TinyCC and MSVC identities) a condition with side
effects that GCC's front end folds also decides what it guards
(`emission/gcc_folding.rs`): `fold` turns `X && 0` into `(X, 0)` and `X || 1`
into `(X, 1)`, through commas, `!` and nested logical operands, so
`d() && 0 && u()` and `if (d() && 0) r();` omit `u` and `r` at `-O0`, as GCC
does, while `d` is still called. The decided left operand becomes the logical
operator's retained branch operand, and an `if` whose arm it elides keeps its
condition in a retained set that lowering evaluates for its effects before the
selected arm. Arithmetic folds such as `X * 0`, and comparisons and casts of
a folded operand, stay unfolded. A `?:`, loop or `switch` condition such a fold
decides is not modeled either: lowering's constant branches still drop the
dead code, but an internal function referenced only there is still emitted.
The same fold answers `__builtin_constant_p` under GCC's rules before the
shared evaluator: a side-effect-free `i && 0`, `i * 0` or `i && 0 ? i : 34`
is a constant, and an evaluated comma, as in `(1, 7)`, is none, since GCC's C
front end keeps it as a `COMPOUND_EXPR`; other GCC folds (`i - i`) are left to
the evaluator.
Every lowering consumer of a conditional or logical operator, as a value, as a
branch condition or in an effects-only recipe, reads the same operand elision
facts before ordinary constant shortcuts. The common operand of GNU `x ?: y`
is always emitted, as Clang binds it before folding. Conditional elision waits
for the result type: Clang's aggregate and complex visitors emit both arms.
VM composite pointer results conservatively retain both operands, preserving
main's behavior until their bound selection is repaired. Branch simplification
operands live in sparse retained facts, keeping expression records at 160 bytes.
In an `if` branch
condition, the recursive logical emitter instead simplifies only `1 && X`,
`X && 1`, `0 || X` and `X || 0`. Nested `0 && X` and `1 || X` retain
both operands unless the whole condition folds. Branch operands record their
regions so a later simplification omits references, definitions and statements
together; lowering reads the retained operand decision. Constant-query integers
take Clang's constant-context value, so semantic integer facts, case labels,
static assertions, static initializer data, standalone values and loop
decisions agree: a comma whose left operand is not constant, and an element
read through a non-`const` array compound literal, are not constant there.
Function code still yields one for both, as in Clang, whose non-constant fold
reads the compound literal and whose `llvm.is.constant` sees the comma's
constant result: the expression records that its emitted value differs, so
lowering evaluates the operators around such a query instead of taking their
constant. Control folding accepts the array read but leaves a discarded-comma
query unknown, since `ConstantFoldsToSimpleInteger` cannot discard its left
operand. Nested queries also stay unknown in control contexts when evaluating
the inner query fails; the constant-context nested-query shortcut is not a
control fold. Loop folding also treats the condition as unknown, and `__builtin_choose_expr` and static initializer data
select by the constant-context value. A discarded comma counts only before an
arithmetic constant; a pointer result is never constant in function code. An unknown query still
emits zero while the control fold can remain unknown.
String-address queries require each integer cast to have exactly the pointer width;
widening an integer after a narrowing cast does not recover the address.
When lowering omits a folded condition, its executable references are unlowered
too; nested static declarations keep their initializer-data references. After
selection, labels inside the selected statements resume nothing, and the code
after the switch follows the selected statements' end. When Clang's collection
fails (a label or declaration it would skip, a `break` inside a collected
statement other than a block, a case range after the match, a case label it
cannot reach through blocks and labels), the switch is emitted unfolded, as
Clang does. Labels and breaks in statement expressions count, as Clang's
`ContainsLabel` and `containsBreak` walk expressions. An expression statement
ending in a call that does not return skips what follows until a label
(`EmitStmt` erases the block without predecessors the call left): a call to
a function declared `noreturn` (GNU, `gnu::` and `__declspec` spellings,
function type attributes, or `_Noreturn` and standard `[[noreturn]]`,
declaration attributes, C11 §6.7.4p8), to `__builtin_unreachable` or
`__builtin_abort`, to a hosted library function Clang's builtin table marks
(`abort`, `exit`, `_Exit`, in GNU modes `_exit`, and `longjmp` or
`siglongjmp` after their buffer typedef), or through any callee whose type
carries the function type attribute: pointers, arrays, members, call results,
casts, typedefs and `__typeof__`, and a conditional when both operands do. A
written type attribute belongs to the function derivation nearest the declared
name, or, after a `*`, to the function type that pointer points to; one a
typedef name or `__typeof__` brings belongs below the declarator's function
derivations, so `NP (*gp)(void)` returns a `noreturn` pointer rather than not
returning. The rest of the same expression is still emitted. Code generation
still visits a block, a label or a declaration after such a call or a jump,
but not a statement it skips whole (any other statement there, which holds no
label), the arm or operand a folded condition skips, or what follows a folded
switch's selected statements; a block-scope static object declared in code it
visits is emitted with its initializer (`EmitStaticVarDecl`), so that
initializer's references are not skipped, and they count as made by the
function where it declares the object. An expression whose paths join in
a block with predecessors ends that state: a `&&`, `||` or scalar or `void`
`?:` whose condition does not fold (unless the `?:` selects between constants,
which a `void` operand is not), a complex `?:` or an ignored-result aggregate `?:`, a product of two
floating complex values, an atomic update `atomicrmw` cannot perform (an atomic
`_Bool` decrement among them), an atomic compare-and-exchange, an atomic
builtin whose memory order is not a constant (unless a library call copies its
object), a `__builtin_fpclassify` that does not evaluate, and a System V
`va_arg` of a type passed in registers (its members judged by their types'
natural alignment, as the ABI classifies them, with no class for an array of no
elements or an unnamed bit-field). A call that does not return changes nothing
in an unevaluated or skipped operand, the operand `__builtin_choose_expr` does
not select among them, nor in an operand of `__builtin_constant_p`, the
object-size builtins and `__builtin_classify_type`, but a join in an operand
Clang emits still counts: a variably modified `sizeof` or `typeof` operand, and
an operand of `__builtin_constant_p` or the object-size builtins without side
effects.
Where Clang emits an operand after
one this analysis visits later (the left operand of a scalar or compound
assignment, or on the Microsoft ABI the arguments before a call's last), a join
in it ends the state too. These rules read the expression's type, so
they run once it is analyzed. A statement
expression's value statement is emitted even after a jump, and one whose body
ends skipped ends its expression statement's code only where it is emitted
itself: not in a skipped or unevaluated operand. A declaration's
initializer does not end the code after it. Neither does a block-scope object
or typedef of a variably modified type, although Clang's
`EmitVariablyModifiedType` ensures an insertion point there and emits the
array sizes and the code after them: the rule needs to know that Clang reaches
the declaration at all, which conditions only Clang folds, the unselected
operand of `__builtin_choose_expr` and a switch without a match can hide, so
such code stays skipped after a jump, as before #113. After a call that does
not return, a declaration that may be variably modified still ahead in the
enclosing blocks keeps the code after the call emitted instead, as it is
without the model of such calls. A typedef name counts as variably modified
there when a block-scope typedef of the function may give it such a type, so
that typedefs coming into scope later cannot change a kept answer. Floating
object reads and explicit casts use the same target rounding as semantic
constant evaluation, including narrowing, underflow and complex-to-real
conversion; unsupported formats stay unfolded. Labels that prevent omission
also preserve the arm's insertion effects and any merge. VLA bounds in
declarations, typedefs and `sizeof` type operands take part in label
collection. Conditional values, including GNU omitted-middle forms, convert to
the result type before further folding. `__builtin_constant_p` checks only
selected generic/choose operands for side effects, walks statement expressions
and honors direct pure/const calls; its operands and those of
`__builtin_classify_type` create no emitted reference. Aggregate read coverage
uses a sorted endpoint sweep, and constant-array `strlen` results are memoized
with their evaluation-depth and weak-horizon dependencies. Literal lengths
reached through constant pointers reuse the decoded literal and offset.
Bit-field and union reads, GNU ranges in `const` initializers and the
unselected operand of `__builtin_choose_expr` remain unmodeled. Distinct-object
address comparisons such as `&x1 == &x2` also remain unfolded. Constant queries still miss `(long)"a" + 1 - 1`, `(long)"a" - 0`,
`(char *)8`, `!(long)"a"`, `(long)"a" == 0`, `(long)"a" != 0` and `__func__[0]`.
These gaps can leave code emitted that Clang skips. For a pure condition
built from constants, addresses and nonvolatile const-object reads whose
value remains unknown, optional local-static retention falls back to the
required/`used` closure in the affected if, value-folding conditional, logical or
foldable-switch region. Deferred definition contexts keep ignored aggregate
and complex conditional visitors and neighboring declarations independent.
This is a retention capability boundary, not a new value or branch fold;
required references and `used` storage remain checked. Parameters and
ordinary runtime loads do not trigger it. The VLA-after-jump gap above
instead omits code Clang revives.
Scalar conditionals omit an unselected constant arm. Aggregate and complex
visitors emit both arms, including member bases, arguments, assignments and
return values. Clang can bypass the aggregate visitor for a constant automatic
initializer; that decision waits for the complete typed initializer plan. A
dynamic sibling member prevents the bypass. A separate potential-constant
initializer scan only limits optional retention when a pure condition needs
an unmodeled fold; it never chooses an arm. Required-only retention propagates
through helper references. A certain path to the same helper restores its
optional locals, and required/used entities stay reachable on either path. Fully
overwritten automatic initializer values use that same required-only policy.
A memoized backwards scan compresses written bit intervals and processes each
interval once; unknown union/range operations conservatively retain values.
It does not change the pre-existing evaluation of overridden initializers. A sparse discarded-result context
follows parentheses, comma
results, selected-expression wrappers, statement-expression value tails and
void casts; expression statements and for initializers/steps start it. Arm
omission is resolved after typing, so nonvoid statement-expression tails stay
available to lowering and omitted tails cannot leak insertion state.
`functions.elided` omits lowering traversal and storage collection
for whole skipped statements and operands; there is no separate `unemitted`
state. A missing insertion point (`dead`) alone still permits simple
statements to collect storage. In `0 && ({ L:; static int a; 1; })`, the
label prevents elision and preserves the static even though the operand is
not evaluated. A constant-query operand has one deferred emission decision, shared by
references, nested definitions and joins. After the ordinary constant fold
fails, Clang emits a real arithmetic operand without side effects, retaining
all its referents; other operands are unevaluated. Within a static or thread-local initializer, the query emits only
its integer value: its operand declarations and all their references are omitted.
Either way its operand is still used in an expression, so an internal
identifier it names needs a definition (C99 §6.9p3, p. 140; PDF p. 152).
A dead automatic initializer holding a label gives Clang an insertion point
(`EmitAutoVarInit`), so the statements after its declaration are emitted.
Declarations after a folded switch's selected break are elided just like its
statements. A void statement-expression tail skipped after a jump retroactively
elides its definitions, statements and references, and lowering supplies its
void result without visiting the tail.
O0-only local-static retention is best effort for unsupported constructs.
A single retry boundary spans the complete output preparation: lowering,
optimization and inline resolution, ABI lowering, verification, backend
support, native frame/encoding and object construction, linking, and
interpreter global/relocation loading. Any refusal retries once without
unreferenced, non-`used` locals and the entities only their initializers
reach. Text and retained-call diagnostics are buffered until an attempt is
accepted. Interpreter preparation loads storage without running constructors
or user instructions; execution happens once, after the retry boundary.
Semantic diagnostics, including emitted BSS initializer checks, still run
before this capability fallback. Required and `used` entities retain their
support checks and diagnostics. The native backend also omits unused internal
TLS objects in named sections it cannot support, and allows an unread internal
initializer to hold a returns-twice function's address. Incoming global
references from instructions, data and aliases are collected once per module
and shared by native support and storage emission.
Static creation-order provenance indexes current writers by bit position,
snapshots only overlapping source runs for range copies, and skips replay for
owners with no emitted symbol references. The module-item planner
joins those identities by emitted symbol and computes the closure of external
definitions with an explicit worklist. Semantic definition constraints still
apply to every analyzed definition, including bodies omitted from emission.
Retained assembler-label declarators and attribute capability refusals also
identify their enclosing function definition. Lowering reports a refusal or
label error only when that definition is emitted; file declarations remain
checked. A `cleanup(f)` variable records a use of `f` by its body. Symbol
aliases are resolved before the planner joins linked entities.
Inline restrictions are deferred until all file-scope declarations are known:
a later non-inline or `extern` declaration can make the body an external
definition (§6.7.4p3,p6, printed p. 112, PDF p. 124). Inline-only external bodies
cannot define modifiable static objects or reference internal identifiers,
including in sizeof operands. Static inline and ordinary external definitions
are exempt. On the `x86_64-pc-windows-msvc` target, as in MSVC and Clang, the
Microsoft ABI emits every inline function as a discardable external definition,
so no body is an inline definition and these restrictions do not apply; the
UCRT's `__inline` functions keep modifiable static locals. Const qualification is checked on the object (or array element);
a const aggregate member does not protect the aggregate's other members.
Unmodeled `__builtin_*` calls receive opaque function results rather
than invented implicit-int return types; explicit visible prototypes still govern
known calls. Opaque results suppress dependent return-conversion errors.

#### Unused entities and values

`unused.rs` implements `-Wunused-variable`, `-Wunused-parameter`,
`-Wunused-but-set-variable`, `-Wunused-but-set-parameter`, `-Wunused-label`,
`-Wunused-function`, `-Wunused-const-variable`, `-Wunused-value` and Clang's
`-Wunused-comparison` and `-Wunused-but-set-global`, in the GCC and Clang
words and on each compiler's own count: GCC's used and read flags, Clang's
references minus discarded assignments, so `a++;` is a read in GCC and only a
set in Clang. `-Wall` and `-Wunused` hold these groups; `-Wextra` holds the
parameter groups, in GCC only together with `-Wunused`. A discarded value warns
by default in Clang alone. Scope exit reports variables and the end of the
translation unit reports file-scope objects and functions. With every group that
needs them off no uses are recorded. `-Wunused-local-typedefs` reports a
typedef a block declares and nothing names. `const`/`pure` calls under
`-Wunused-value`, `-Wunused-result`, and a value in a statement expression's last
statement, which Clang reads, report nothing; a discarded statement expression
takes that statement's warning under Clang's rules (`isUnusedResultAWarning`),
which Clang drops when a macro's body or argument placed it, unless parentheses
or `__extension__` surround the statement expression (`DiagnoseUnused`).

Clang reports these in source order. The GCC identity reports them when GCC
does, and a semantic diagnostic's `ReportOrder` places it there for the
reporter, which otherwise sorts each file's warnings by location. Leaving a
block (`pop_scope`) reports its variables and labels at its closing brace,
latest binding first; an ordinary label is bound in the function's outermost
block where it is first named. The end of a function (`finish_function`) then
reports `no return statement`, the parameters only set, the function's local
typedefs while no error that `-Werror` did not make has been reported, and the
unused parameters. GCC counts an error once it has read it: a preprocessor or
parser error counts from the end of each function that it is read at or before
the closing brace of, by where it was read (so an error in a header counts where
the header is included, and in a header read more than once, at the inclusion
whose reading the preprocessor reported it in), and an error at the end of the input counts in a
function it leaves open. After the unit come the undefined internal functions, the
middle end's `control reaches end` (not under `-fsyntax-only`), and the
internal objects and functions nothing uses, in the reverse of the order GCC's
symbol table gained them: an object at its first declaration, a function at its
definition.

An attribute's identifier arguments count as references, so a `cleanup` or
`malloc` function is used; a string names its target for `ifunc` and, in GCC,
`alias` and `weakref`. GCC also withholds these warnings when a system header
spells the token they point at, as a system macro's body does, its label warning
aside; Clang goes by the invocation. A `sizeof` of a variable length array and a
cast to a variably modified type have an effect for GCC, and so does reading an
atomic lvalue that is not `register`, which is a call to `__atomic_load`; an
operand of `&` is not read. A comma's left operand takes the same checks as a
statement. GCC reports a discarded value where its tree is: a caret at the
operator (a cast's `(`, a conditional's `:`, a subscript's `[`) and a range over
the whole expression, parentheses included, which GCC's format underlines
around the caret; a name, a constant and a value GCC folds to one have no place,
and take the statement's first token. A cast to the operand's own type is the
operand at the cast's place, and `c_fully_fold` turns a comma whose left operand
does nothing into its right operand at the comma's place. The renderer draws a
GCC range from its first token to its last only when both are spelled in the
caret's file and come from the caret's expansion, from its replacement list or
its arguments as the caret does (`layout::maybe_add_location_range`), and the
caret alone otherwise, so a macro inside the range draws nothing at its
definition. Clang's discarded-value
warnings, comparisons aside, stay out of what `Analyzer::evaluation_inhibited`
says is not evaluated and of what `reachability.rs` finds unreachable.

`reachability.rs` answers `DiagIfReachable` and `DiagRuntimeBehavior`: a warning
that asks waits until its function is analyzed, and then a walk in execution
order reports it if it reaches the warning's expression. The walk follows what
Clang's CFG builder does. `reachability/known_conditions.rs` holds
`tryEvaluateBool`, with the evaluator ignoring side effects (`(g(), 0)`, `x && 0`)
and the tautologies it recognizes (`x & 0`, `(x & 8) == 1`, `x == 1 && x == 2`,
`!x && x`). A
constant switch reaches only its matching case, a switch whose labels cover its
enumeration leaves `default` and its end no edge, an unreferenced label starts
nothing, and `__builtin_trap` and `__builtin_assume(0)` end the path. A simple
assignment runs its right operand first and a compound one its left. The `dead`
flag does not serve here: it reports code generation's insertion point, which
stays after `__builtin_trap` and exists in a loop that never runs. Local labels
are told apart by their declaration.

Under Clang's rules every `DiagRuntimeBehavior` warning bcc gives waits there:
shift counts, zero divisors, a negative value shifted left, constant
conversions (int-to-float included), sign and tautological comparisons, null
arguments and discarded values. They come out at the function's end, after what
Clang reports at once, in the order Clang queues them: an operator's or a
call's as it is built, and the checks of a full expression's conversions once
it is finished, in the order Clang's `AnalyzeImplicitConversions` walk reaches
them (`reachability/completion.rs`), or once a declaration's initializer is
finished. A compound literal's wait for the full expression around it. The walk
takes an initializer list's expressions in the order of the subobjects they
initialize, which the initializer checker's override tree
(`initializers/overrides.rs`) records as Clang's structured list holds them: an
expression a later designator overrides, or an excess one, is not checked, and
one a range designator wrote is checked for each element. An expression the
tree does not account for, as after a range too long to record each element of
or a designation with several ranges, never counts as overridden: the list is
then checked once per expression in written order. An initializer Clang rejects
outright (a flexible array member's or a variable length array's, or one with
an invalid designator) becomes its recovery expression, whose conversions Clang
does not check; bcc keeps their warnings in written order and reports them
where its reachability walk reaches them, even after an error. What the walk
does not read stays silent, as an unevaluated operand does, where Clang queues
nothing, save an operand a `_Generic` or `__builtin_choose_expr` drops outside
any unevaluated operand: Clang's graph does not hold it either, and Clang takes
it for reachable. A conversion check there stays silent unless it belongs to a
statement expression's own full expression, since Clang's conversion walk does
not look into the dropped operand. After an error that is no promoted warning
(`hasUncompilableErrorOccurred`), every queued warning the walk comes to comes
out, reachable or not. Outside a function a file-scope initializer's warnings
come after what Clang reports at once in it, and the `dead` flag stands for the
initializer's own graph.

#### Uninitialized variables

`uninitialized.rs` reports Clang's `-Wuninitialized`, `-Wsometimes-uninitialized`,
`-Wuninitialized-const-pointer` and `-Wconditional-uninitialized` when a function
is finished, as `AnalysisBasedWarnings::IssueWarnings` does after the
fall-through check, and only under Clang's rules, with no error so far and one
of the groups on where the function begins. GCC's warnings of these names come
from its optimizer and are not modeled. The warnings name blocks of Clang's
control-flow graph: a branch's terminator, the case label a switch reaches, and
the order blocks were created in, which orders the variables. So
`uninitialized/cfg.rs` builds that graph as `CFGBuilder` does, backward, visitor
for visitor, with the pruned edges of `known_conditions.rs`, and keeps only the
elements the analysis transfers: references to tracked variables (local scalars,
vectors and records with a member that holds data) classified as Clang's
`ClassifyRefs` does, assignments, declarations, and calls that return twice.
`uninitialized/values.rs` runs `runUninitializedVariablesAnalysis` to its fixed
point and `getUninitUse`'s walk back from each use that may be uninitialized,
and `uninitialized/report.rs` words them as `DiagnoseUninitializedUse`: each
variable once, at its most certain use, with the notes at the use, at the
branch to remove and at the initializer to add. A function holding something
the graph cannot follow exactly (a designated or overflowing initializer that
reads a tracked variable, `cleanup`, `asm goto`, a nested function, SEH)
reports nothing. A differential corpus of about 1,000 generated programs
matched Clang's warnings and notes line for line, and Clang's own graph dump
(`-analyzer-checker=debug.DumpCFG`) block for block.

#### Boolean operations

`bool_operation.rs` implements `-Wbool-operation`, which `-Wall` holds in both
compilers. GCC reports `++` and `--` of a `_Bool` and `~` of a `_Bool` or of a
truth value as it builds the operator, with `did you mean to use logical not?`
after the `~`; whether the operand is a truth value goes by the tree GCC builds
for it (`parentheses/truth_operand.rs`), past its commas' left operands, so a
cast to `int` of a comparison counts and a comparison GCC folds does not. Clang
reports only `~`, of an operand `Expr::isKnownToHaveBooleanValue` finds 0 or 1,
as its walk of the finished full expression meets it (`AnalyzeImplicitConversions`):
with the range of the operand there, parentheses included, in the words that it
always evaluates to true when that operand converts to `_Bool`, and never in an
operand of `sizeof` or a `_Generic`'s controlling operand. The walk steps through
parentheses, `__extension__` and the operand a `_Generic` or
`__builtin_choose_expr` selects (`IgnoreParensSingleStep`), so the selection is
the range of a `~` its selected operand holds, and a `~` in another operand is
never reported: the operand `__builtin_choose_expr` does not select records
none, an unselected association's `~` is dropped with the association's other
held warnings, and one the association itself holds when the selection is done.
A `~` waits as a `PendingNegation` until what takes its value is known: an
assignment, argument, initializer or return conversion reports it, and otherwise
the expression that took it, or the end of its full expression. A statement
expression's statements wait apart from the expression around it.

#### Comparisons and initializers under `-Wextra`

`sign_compare.rs` implements `-Wsign-compare` and GCC's word for the same
conversion in a conditional's operand. `missing_fields.rs` implements
`-Wmissing-field-initializers`, walking a braced list against the types without
modeling brace elision, so a list that elides braces reports nothing at its
level. A typedef name is spelled from its canonical type, as everywhere in bcc.

The compilers decide whether a signed operand can be negative differently, so
each has its own reading: `folded_sign` follows GCC's nonnegative test on its
folded tree, computing from the operands what `fold` leaves (unary plus, a constant
condition, a zero product, identical operands that cancel, and clamps that fold
to `MAX_EXPR`) and what `tree_expr_nonnegative_warnv_p` proves of it (masks moved
through casts and shifts, a sum only of zero extensions, the bit-counting
builtins), with `shorten_compare`'s constant results, and `clang_range` ports Clang's `TryGetExprRange` for both operands, with its
tautology check. Neither warns in an operand that is not evaluated, and Clang not
in what `reachability.rs` finds unreachable either, where GCC warns. GCC withholds
the sign warning when a system header spells the operator. It reports a missing
field at `input_location`, which only the first token of a line and the token
after a tag's keyword move, so a system header's macro that spells the tag hides
the warning for the rest of that line, and the initializer's own spelling does
not matter.

#### Implicit conversions (`-Wconversion` and its family)

`implicit_conversions.rs` ports Clang's `AnalyzeImplicitConversions` and
`CheckImplicitConversion` for the Clang identity (C99 §6.3.1.1-§6.3.1.8,
printed pp. 42-45, PDF pp. 54-57): a finished full expression, a statement's
condition and a `case` value are queued while the function is analyzed, and
the function's end walks them when a group of the family is on (or a
`#pragma` could turn one on), so with every group off nothing is queued.
With only the groups Clang turns on by default, a full expression is queued
only when a conversion semantic analysis recorded in it may draw one of their
warnings (an enumeration on either side, a constant that does not fit an
integer target, a bit-field store: `has_candidate_conversion`), so default
flags walk the candidates and not the function. The
walk follows Clang's: each operand with the type the usual arithmetic
conversions, an assignment, an argument or a return give it
(`resolved.conversions`), the conditional operator's arms against its
result, comparisons and compound assignments by their own rules, and enum
arithmetic (`-Wenum-enum-conversion`, `-Wenum-float-conversion`,
`-Wenum-compare`). What a value can hold is `clang_range` (`TryGetExprRange`
with its approximation), shared with `-Wsign-compare`. A constant's change is
`-Wconstant-conversion` where the code runs (as `DiagRuntimeBehavior` asks),
and a floating constant's text is APFloat's (`implicit_conversions/float_text.rs`).
A warning is given only where bcc has established what Clang establishes.
What Clang's constant evaluation makes of an integer expression is one
module, `clang_constants.rs`, with one answer (`ClangConstant`: a value bcc
established, a value Clang finds that bcc cannot, or none) for each of the
two ways Clang asks. `clang_integer_constant` is `getIntegerConstantExpr`:
`clang_ice` follows `CheckICE` from the syntax (literals, enumerators, C23
named constants, `sizeof` of a complete type, integer casts and the explicit
cast of a floating constant that fits, the operators with Clang's rules for a
comma, a quotient by zero, `&&`, `||` and `?:`, and the operand a selection
selects), and evaluates in a constant context what `CheckEvalInICE` takes by
value: a builtin's call, `offsetof`, and a `?:` on `__builtin_constant_p`,
where reading a `const` object is allowed and an undefined operation refuses
the expression. Arithmetic that overflows and a shift by an oversized count
stay integer constant expressions with the value Clang's evaluator folds (C99
§6.6p4, printed p. 95, PDF p. 107). The int-to-floating constant check, a
shift count, a divisor and the constant of a tautological comparison ask it.
`clang_folded` is `EvaluateAsRValue` outside a constant context, as
`TryGetExprRange` and the walk evaluate an operand: an operand Clang's
evaluator may fold (`may_fold`: nothing read or called on the way to its value
but what the evaluator ignores) and bcc's does not is unknown, unless the
evaluation fails for Clang too (`evaluation_refused`: an undefined operation, a
builtin's call bcc folds but that gives no value, as `__builtin_abs(INT_MIN)`).
Checks ask through two questions: one that needs a value to warn asks
`value_unknown` and treats unknown as silence (as does a range computed from
one, `ConversionState::unknown`, kept with each memoized range), a missed
warning rather than a false one; one that needs a value to stay quiet asks
`known_value`, where only a value bcc established counts and the ranges decide
otherwise, as a failed evaluation leaves `-Wsign-compare` to Clang's.
`__builtin_constant_p(E)` has three answers outside a constant context
(`clang_query_answer`): 1 when `E` folds (its constant-context answer, unless a
query nested in it is itself unanswered), 0 at once when `E` has a side
effect as `Expr::HasSideEffects` counts them (an assignment, an increment, a
`volatile` read, a call of a function not declared `const`), and none
otherwise, which leaves a check to the ranges; a constant context answers 0
for every `E` that does not fold. Clang's fold takes a signed overflow, an
oversized shift and an integer constant converted to a pointer.
`semantic_analysis/tests/clang_constants.rs` checks `clang_integer_constant`
against the pinned Clang's answers for each builtin with each kind of argument
and for each operator form (`scripts/clang_constant_table.py`, `--check`).
Clang's overflow check of a finished full expression
(`CheckForIntOverflow`) evaluates it with the evaluator of its type, which
gives up on an assignment of any type but a non-atomic integer before it
evaluates either operand, so no `-Winteger-overflow` is reported under one
(`overflow_walk_step`). The
older checks made as an expression is analyzed (constant, literal and
int-to-float conversions, `-Wsign-compare`) follow the same rule: none in an
operand Clang never evaluates or a `_Generic` association, nothing converted
to an atomic type, no constant conversion of a value a bit-field store
already truncates, and nothing folded through an undefined operation
(`folds_undefined`).
Each root's reports are ordered as read at its last token
(`ReportOrder::ReadAt`), where Clang checks the full expression, so they keep
reading order under `-ferror-limit` though the walk runs at the function's end
(`docs/design/diagnostic-order.md`). Clang spells a typedef with its `aka` sugar; bcc's types carry no
sugar, so its words name the canonical type, as `-Wsign-compare`'s do. GCC's
`-Wconversion`, `-Wsign-conversion`, `-Wfloat-conversion` and
`-Warith-conversion` are not modeled: their flags are accepted and warn
nothing, and `docs/research/conversion-warnings-2026-12-25.md` counts what
that misses.

#### Implicit fallthrough

`-Wimplicit-fallthrough` reports a `case` or `default` label that the code
before it can run into (§6.8.4.2, printed pp. 134-135, PDF pp. 146-147), and
checks where a `fallthrough` statement stands (C23 §6.7.13.6, printed
pp. 146-147, PDF pp. 159-160). The compilers answer from different models, so
`reachability/` holds one for each.

Clang asks its control-flow graph (`DiagnoseSwitchLabelsFallthrough`): every
`case` block and the function's entry are reachable, and a label warns if a
reachable block other than the `switch` itself leads into its block without
ending in a `fallthrough` statement. `reachability/fallthrough.rs` runs the
reachability walk once more with every label reached, recording which
statements start and end reachable, which conditions can be false, which loops
and switches a reachable `break` leaves and which labels a reachable jump
names. It then reads each label in source order with what leads to its start:
the statements before it in its block (through null statements and empty
blocks, which the graph does not hold), the edge of the condition that guards
it, a `do` statement's back edge, or the empty block of a label right on it,
which Clang takes for good. So an inner `switch` without `break` leads on only
by its own edge and is quiet, code after a `return` is quiet, `if (0)` still
warns by its false edge, and a label right after a user's label is never
checked. A label carries the two notes only when no block that leads to it is
annotated, the `fallthrough` one only if the blocks after the label hold
nothing up to a `break` (past the end of a nested `switch` too), and none
inside a macro's expansion. An unreachable block that leads into a label's
block annotates the fall with the last `fallthrough` statement it holds:
the block runs back to a label, a jump or a call that does not return, a
statement expression of straight-line code is part of it, and the block
that ends in an `if` condition leads into both branches when nothing in the
condition begins a block, into the `then` branch past a chain of `||` and
into the `else` branch past a chain of `&&`, never by an edge a known truth
removes. A `fallthrough` statement no
label's check read is an error once the labels are done; one outside any
`switch`, or on a statement that is not empty, is an error where it stands.
Reports come in Clang's block order, which is source order except that the
label whose block holds a `switch` statement's condition follows that
statement's own labels.

GCC asks nothing of a graph. As it gimplifies a `switch` it reads the flat
statement sequence the body became and looks at the statement left before each
label, so `reachability/gcc_fallthrough/` reproduces GCC 14.2's lowering at
`-O0` as far as the check reads it (`lowering.rs`, `expressions.rs`): an `if`
as a conditional jump with artificial labels (and `shortcut_cond_expr`'s jumps
for `&&` and `||`), loops with the body before the condition, a nested
`switch` or a block with declarations as one scope, and an expression
statement by its last evaluated part. GCC's front end folds before the
gimplifier reads the tree, so a constant condition is decided first
(`gcc_condition_truth`): an arithmetic constant expression, an address that
is never null, and what `!`, `&&`, `||`, `?:`, `|`, `&` and `*` make of those,
with an operand that has no side effect dropped beside one that decides.
`1 ? die() : g()` is `die()`, `0 && x` nothing, and `if (1 && c)` is
`if (c)`; a conditional expression folded away leaves its operand at the
conditional's place. An operand with a side effect is kept beside the
constant (`omit_one_operand`): `f() || 1` is `(f(), 1)`, and an `if` on it
evaluates `f()` and then reads the constant (`gcc_kept_truth`), as it does
the left operands of any comma in its condition; a loop's condition is
constant only without such an operand. Each `&&` and `||` is folded once per
function, a chain of them without recursion, and `shortcut_cond_r`'s jumps
come from a stack of work, so a condition of any length costs linear time.

An expression statement whose value is unused ends in the statement GCC
leaves last (`gcc_last_effect`): its operands are evaluated for their effects
after folding put a variable operand of a commutative operator second, each
call a statement and each read of memory (a static or volatile object, an
aggregate, through a pointer) one that falls through, so `(void)(die() * 0)`
and `y = die()` with `y` a register cannot fall through while
`(void)(die() + c)` and `c = die()` can. A conditional expression statement
is an `if` without the operand that has no side effect, and no statement at
all as the body of an `if` or a loop when it has none. GCC's parser drops a
`break` or `continue` after a statement that cannot fall through as it parses
it (`c_finish_bc_stmt` asks `block_may_fallthru`, for which the assignment of
a call that does not return does not, unless the value is converted first, as
for a bit-field narrower than its type). The false label of a constant true
condition is one no branch reaches only when no `else` with a side effect
follows it. A
scope GCC ends in a `finally` ends in a statement with no place but the
scope's: one that declares an array, a structure or a union (whose storage
GCC marks dead there), a variable length array (after which it restores the
stack) or an object with a `cleanup` function, whose `finally` begins after
the declaration, so that the first label after it in the block has nothing
before it to fall from. A variably modified type evaluates its bounds at the
declarator, for a pointer or a `typedef` too. A statement expression among an
expression's operands is a scope before the statement that reads its value.

A label warns when the statement before it may fall through or is a label a
condition falls to (`checking.rs`), at that statement's or condition's place,
with a note at the label where it is spelled; never when the label's
statements begin with a jump (a `break`, a `goto`, a `return` without a
value, a `while` or `for` loop) or when nothing follows it in its sequence,
as the last label of a `switch` or of the statements a `finally` follows, and
code that cannot run counts like any other.

The GCC identity warns only where that answer is certain: a deliberate
deviation, so that it may miss a warning GCC gives, which loses only the
diagnostic, but does not give one GCC would not, which would fail a
`-Wextra -Werror` build GCC accepts. The lowering approximates some of GCC's
steps, and notes each where its statements end (`Lowering::approximate`):
folding a condition by any rule but that of an integer constant expression
(an address, a floating constant, `x | 1`, `x * 0`, `x == x`, a conditional
operand, an operand kept for its side effect as in `f() || 1`); a conditional
expression statement unless its condition is such a certain one and each
operand surely has a side effect or is a constant (equal operands GCC folds
to one, and which side effects it sees, `TREE_SIDE_EFFECTS`, which a call of
a `const` or `pure` builtin lacks); a call that does not return inside a
larger expression, whose value GCC may convert or store after it; the side
effects GCC sees in the `else` of an always-true condition; an expression
statement GCC may reduce to a read of memory or to nothing (a call of a
`const` or `pure` builtin such as `abs` or `strlen`, a GNU builtin form, a
discarded read); a statement expression that holds more than declarations and
expression statements; and the `break` GCC's parser drops after a statement
that cannot fall through. A label does not warn when such a step was taken
since the label before it, unless plain statements (calls, stores, jumps)
follow the last one: those decide what falls to the label whatever came
before them (`Lowering::settle` notes the end of a statement that ends in an
approximated one). Nor does a label right before statements GCC may begin
with a jump or leave out: a statement expression that begins with one, a loop
or an expression statement whose folding is approximated. The common cases
keep their warnings: `case 0: g(); case 1:`, `if (c) g();`, an `if` without
an `else`, an `if` and `else` on a variable condition, loops on one,
`do ... while (0)`, constant conditions that are integer constant
expressions, and calls of ordinary functions. GCC then checks that each `fallthrough` statement comes right before a
`case` label, which no option controls: GCC 14 reads every one, where GCC 13
stepped over the statement after one it removed and rejected a second in a
row. It rejects one outside every `switch` once it expands the functions.

All of it is the middle end's, so it waits for the end of the unit and
`-fsyntax-only` says none of it. GCC gimplifies only what it emits
(`emission.rs`): always a function that is not declared `inline`, a nested
function and an external definition; never a C99 inline definition or GNU's
`extern inline`; and a `static inline` function only when something it emits
uses it, in an evaluated operand that no constant condition removes. The
order is GCC's too (`analyze_functions`): the symbols it always emits (the
functions above, an inline definition a later declaration made external, and
the static objects, whose initializers may name a function) in the order of
their definitions, each followed by the `static inline` functions it is first
to use, depth first, wherever they are defined. This is the `-O0` rule; with optimization GCC also drops an
unused `static` function and emits an inline definition it inlines, which is
not modeled.

A comment GCC takes for the statement is read where comments are lexed
(`preprocessor_tokenizer/scanning/fallthrough.rs`), from the text
translation phases 1 and 2 left, so a trigraph or a spliced line inside it
reads as GCC reads it. By the level the command line gives
`-Wimplicit-fallthrough=`, the comment's whole text must match; it marks the
next token of its file, a directive's `#` included, and a comment on a
directive's line marks only a token of that line, so that a `#define` keeps
the mark on its replacement list. The mark is a bit of the token's spacing
byte (GCC's `PREV_FALLTHROUGH`): it travels through macro replacement with
the token, as an argument's token or a body's, a `##` keeps its left
operand's, and a macro name that is replaced loses it. Phase 7 records the
marked tokens it hands the parser, and a label is exempt when its first token
is one. No source text is read again, and a unit that reads no such comment
(another identity, level 0 or 5, or `-E`) lexes as before. A pragma that
turns the warning on sets no comment level: GCC hands its preprocessor the
command line's once, so no comment counts in a unit the command line left the
warning off in. It does set the option's value, which GCC reads once the unit
has ended: a unit whose last value is 0 reports no label
(`Context::gcc_fallthrough_off_in_unit`). Clang reads no comment.

Known differences: Clang's note names `__attribute__((fallthrough))` or, from
C23 on, `[[fallthrough]]`, and never the user's macro that spells it
(`getLastMacroWithSpelling`); Clang's `-Wunreachable-code-fallthrough` is not
reported. Of GCC's `-Wattributes` checks of the attribute's form, the
parameter and the attribute on a declaration are reported, and a repeat or a
missing `;` is not (GCC's `'fallthrough' attribute not followed by ';'` before
it ignores the attribute on a declaration, and on a member, which it ignores
too); its hard errors for arguments in the `[[...]]` spelling are not
reported, nor those of a GNU attribute before a statement that is not `;`,
which GCC's parser takes for the start of a declaration
(`__attribute__((fallthrough)) g();` is a syntax error there). A label a
macro wrote has its `note: here` where the macro spells it, without GCC's
`in expansion of macro` note, except a system header's macro, whose label is
where the macro is invoked. GCC also keeps an object whose address is taken in memory,
which is not modeled: a block that holds one and no array or structure warns
at its last statement rather than at its `{`. An expression statement with no
side effect lowers to nothing, where GCC still loads a global operand (`*p;`,
`c && 1;`) and warns at it, and a compound literal's initialization is no
statement. GCC folds a few more conditions than bcc knows to approximate,
as `u >= 0` for an unsigned `u` (which `-Wtype-limits` reports under
`-Wextra` anyway), so that a label after such an `if` may still warn where
GCC's does not. A `cleanup` object a `case` label jumps past is
rejected under every identity, as Clang does (`cannot jump from switch
statement to this case label`), where GCC accepts it and runs the cleanup at
the scope's end: lowering lets a jump enter a cleanup region only from its
own initializer, so the GCC behaviour would need a lowering change.


#### Format strings

`format.rs` implements `-Wformat` and its groups for calls to the standard
library's `printf` and `scanf` families (by name, with external linkage, in a
hosted mode where `-fno-builtin` leaves them builtins, and declared in the
library's shape; `__builtin_` forms always) and to functions with GNU
`format(printf|gnu_printf|scanf|gnu_scanf, N, M)`, on the Linux and Windows
targets; the attribute may also sit on a function pointer or a member that
points to a function, and its operands are integer constant expressions. Each
compiler reads the format its own way: `format/gcc.rs` ports GCC 14's
`c-format.cc` (its conversion tables, flag pairs, operand numbers, scan sets
and `check_format_types`, which compares the argument after the default
argument promotions), and `format/clang.rs` ports Clang 23's format-string
parser and `ArgType::matchesType`, which looks through a promotion to the
argument's own type, or to the parameter's for a function without `...`. On
Windows GCC reads `printf`, `scanf` and `format(printf)` as MinGW's
`ms_printf` and `ms_scanf` (`msformat-c.cc`: `I32`, `I64` and `I`, no `hh`,
`z`, `t`, `j`, `%m` or `%F`), and Clang applies the Microsoft C runtime's rules
(`I64` and `w`, `h` on character and string conversions, `%Z`, no `L` on an
integer). `format/literal.rs` follows the format to its string literals
(`u8` ones included: casts, both arms of a conditional unless its condition is
constant, the selected expression of `_Generic` and `__builtin_choose_expr`,
`format_arg` calls, `const` objects cut to their declared extent, and constant
offsets into a string) and maps each byte back to its spelling, so a diagnostic points at the conversion it is about. GCC reports
there when the string's first token holds the conversion and otherwise at the
string with a "format string is defined here" note; Clang reports a type
mismatch at the argument. `attributes/formats.rs` checks and retains `format`
and `format_arg`, each compiler with its own errors and warnings.

GCC's `-Wall` is its `-Wformat`, `-Wformat=2` adds `-Wformat-security` and
`-Wformat-nonliteral`, and its groups report only while `-Wformat` is on;
`-Werror=format` reaches the first level's groups and `-Wno-error=format`
does not. Clang reports the whole group by default and controls each part on
its own, `-Wnonnull` included; its `-Wformat-nonliteral` holds Clang 23's
`-Wmissing-format-attribute`, whose suggested attribute the caller then has
when its definition is its first declaration, and `-Wpedantic` turns on
`-Wformat-pedantic`. GCC reports what concerns the call as a whole at its
`input_location`, the first token on the line of the closing parenthesis. Typedef names in argument types are spelled as their
types, as everywhere in bcc, and a string a macro's body wrote is reported at
the invocation, without the compilers' macro notes. `strftime` and `strfmon`
formats are not read, though GCC's non-literal warning covers `strftime`'s,
and GCC's middle-end
`-Wformat-overflow` and `-Wformat-truncation` are not modeled. GCC gives a
typedef's `format` to the function type, so a pointer declared with the
typedef has it too; bcc keeps the attribute only on what declares it.

#### Remaining backend and quality work

- A function that returns a value, or is declared `noreturn`, and whose end
  control can reach is reported (`-Wreturn-type`, and the `noreturn`
  reports) by `reachability/return_flow.rs`, which follows control through
  the analyzed function as `reachability.rs` does for the warnings above. A
  `void` function is not examined, hosted `main` is exempt under Clang's
  rules, and the analysis is skipped when the warning options disable its
  reports. Under Clang's rules it stops, as Clang's analysis-based warnings
  do, once an error that is no promoted warning has been read
  (`hasUncompilableErrorOccurred`): a warning `-Werror`, `-Werror=`,
  `-pedantic-errors` or a pragma made an error, an extension diagnostic
  included, does not stop it. `-Wimplicit-fallthrough` reports a `case`
  that control falls into: under Clang's rules from the same walk, and
  under GCC's from the statement sequence GCC lowers the body to (see
  [Implicit fallthrough](#implicit-fallthrough)).
- Lowering builds the executable control-flow graph from the retained
  statement and control facts: labels and branch targets, switch dispatch,
  runtime VLA allocation and extent evaluation, automatic lifetime cleanup,
  return values and, in ABI lowering, the calling convention
  ([middle-end.md](middle-end.md)). Semantic analysis itself retains no
  control-flow graph; the computed-goto target set is retained per function.
- What lowering still refuses is listed by `Construct` and
  `LoweringErrorKind` in `src/lowering/errors.rs`. On the semantic side these
  are the unmodeled extension types under "Boundaries carried forward" in
  Stage 2, the attributes analysis accepts without a meaning for code
  generation (`UnsupportedAttribute`), builtins without a contract, and a
  builtin whose contract lowering cannot meet for one use (a
  `__builtin_clear_padding` plan beyond its run budget, `UnsupportedBuiltin`).
- The existing parameter-inspection metadata still uses source provenance;
  definition binding and K&R comparisons use suffix identity. Lowering reaches
  a definition's parameter bindings through its `FunctionRecord`; other
  parameter sites, such as nested prototypes, have no retained index.
- Initializer materialization, implicit object bytes, relocations and
  emitted-symbol selection are lowering's work, from the retained initializer
  plans and definition records. Definition records distinguish inline-only
  bodies from externally provided definitions.

## Validation

Unit tests cover type interning, compatibility and composite types, layout,
integer/floating constant evaluation, expressions/conversions, current objects,
scopes, linkage, and tags. Deep-input tests check
that traversal stays iterative: 100,000 pointer derivations, 100,000
compatibility derivations, 10,000 nested blocks, 100,000 expression parentheses,
100,000 unary operators and 100,000 additions. Layout and expression-sizeof expectations were
checked against Clang `_Static_assert`s for `x86_64-unknown-linux-gnu`. Each
semantic diagnostic has a rendered golden fixture, and `tests/allocation_count.rs`
checks that declarations, expressions, initializers and their diagnostics allocate
only from arenas. The same harness requires every ordinary and parser-stress
benchmark input to remain diagnostic-free through `sema`.

The `Semantic analysis` Criterion group runs phases 1-7 plus semantic
analysis over the same inputs as `Parser` and `Parser only`; the difference
from `Parser` is the cost of analysis.

Integer constant evaluation stores 128-bit patterns plus width and signedness.
Unsigned high-half patterns use `u128` arithmetic and formatting. A `_BitInt`
wider than 128 bits whose value `i128` does not hold names its exact
two's-complement limbs in the analyzer's interned table
(`semantic_analysis/wide_integers.rs`), which every folding site reaches
through `WideIntegers` and which `SemanticTranslationUnit` keeps for lowering
(`integer_limbs`, `integer_float_bits`) and inspection. Its division relies on
the linker flags in `.cargo/config.toml` that keep `compiler_builtins`'
`__divti3`/`__modti3` across linker-plugin LTO (see the README's LTO section).

### Diagnostic survey and triage

All 14 `.c` files in `test-programs/` completed without crashes or timeouts.
Comparing default compilation with syntax-only inspection found zero new semantic
errors; the 23 existing preprocessing/syntax errors were unchanged. This small,
mostly preprocessor-oriented set is not sufficient evidence of C99 conformance.

The 21 new semantic diagnostic fixtures produce 30 semantic errors and one
function-qualifier warning. Linux Clang
with `-std=c99 -pedantic-errors` also rejects every fixture. Sample triage:

| Input | Classification and independent check |
| --- | --- |
| `sema-duplicate.c` | Genuine: repeated automatic declaration and automatic followed by same-scope extern; Clang rejects both. |
| `sema-enum-range.c` | Genuine under `-pedantic-errors`: values outside int are the C23 extension Clang also reports, and Clang also rejects a negative member beside one that needs unsigned long. |
| `sema-member.c` | Genuine: void member and a flexible array before the last member; Clang rejects both. |
| `sema-flexible-extension.c` | Genuine under `-pedantic-errors`: the four GNU flexible-array forms violate §6.7.2.1p2 or p16; Clang reports the same four as extensions. |
| `sema-overflow.c` | Genuine C99 ICE constraint; Clang accepts folding only as a GNU extension and rejects it in strict mode. |
| GNU literal zero array in existing policy fixture | Initial sema rejection was a false positive; fixed to use shared parser/extension policy without duplicate diagnostics. Computed zero uses the same policy. |
| `sema-function-qualifier.c` | Genuine undefined behavior under C99; emitted as a warning, while strict Clang promotes its ignored-qualifier extension warning to an error. |
| Old-style prototype and body parameter types | Positive promoted short-to-int and float-to-double examples accepted by Clang and retained as regressions. |

The 12 retained syntax torture regressions pass. The Stage 3 survey below also
exercises the complete semantic CLI.

The defensive `UnknownTypedef` kind is reached only when the parser's typedef
classification and semantic scopes disagree. Well-formed source did reach it
while a nested-declarator function definition bound the wrong parameter list
(`typedef int b; int (*fp(int a))(int b) { b x = a; }`); Stage 3 binds the
defining list, and no other well-formed path is known. Its constructed resolver
unit test replaces a source golden; the other Stage 1 kinds have rendered source
goldens.

Stage 2 adds 28 diagnostic fixtures, covering every new semantic kind and the
shared implicit-function extension policy; the existing overflow diagnostic now
also covers arithmetic initializer evaluation. Linux-target Clang rejects every
negative fixture under its matching standard with `-pedantic-errors`.
The ordinary survey still has 14 files, 23 preprocessing/syntax errors and zero
additional semantic errors. The positive shared `expression-sizeof-probe.c`
checks inferred arrays, compound literals, strings, promotions, complex sizes and
pointers through both sema and Clang static assertions. This corpus and the unit
tests establish regression protection, not general conformance.

Stage 3 adds 36 diagnostic fixtures for 30 new semantic kinds and the shared
extension policy: 39 rendered errors and five warnings. Positive and negative
unit tests cover each rule; explicit work-stack tests use 10,000 nested
if/while/block statements and 10,000 chained cases. Allocation tests cover the
new paths, synthesized definitions, invalid statements and deep nesting. All
canonical checks pass with `CARGO_BUILD_JOBS=8` and the configured fat LTO.
The ordinary 14-file survey matches an archived Stage 2 CLI exactly: 23 existing
preprocessing/syntax errors and no additional diagnostics or crashes. Linux-target
Clang was run for every file and each new golden. Clang accepts the incomplete
tentative-array fixture with the same one-element warning; it warns rather than
errors on the modifiable-static inline fixture, and needs an optional warning
flag for the unused static declaration. Sema's severities follow the Stage 3
contract: inline restrictions are errors and unused undefined static functions
warn by default.

The GCC 15.2.0 torture corpus comparison uses `scripts/run_gcc_torture.py`, six
workers and the cached corpus without modifying it. The baseline CLI is built
from a `git archive` export of Stage 2 commit
`d06ebdf33c1e54f9781e1a7c193f6e5ec903da77`, with a separate target directory and
a copied LLVM toolchain. Both builds use plain `cargo build --bin bcc-rust` and
the same configured linker-plugin fat LTO. Rebuild the plain CLI after the
feature-enabled allocation checks: `benchmarking-internals` replaces its entry
point with a benchmark loop. GCC 13.2.0 targets Windows x86-64;
independent Clang checks target `x86_64-unknown-linux-gnu`.

| Survey measure | Stage 2 baseline | Stage 3 |
| --- | ---: | ---: |
| Raw inputs surveyed | 3,878 | 3,878 |
| Raw accepted / diagnosed | 3,069 / 809 | 3,119 / 759 |
| GCC C99 pedantic accepted | 2,874 | 2,874 |
| GCC-accepted raw inputs accepted / diagnosed by bcc | 2,327 / 547 | 2,352 / 522 |
| Header-free GCC C99 preprocessed inputs | 2,596 | 2,596 |
| Preprocessed accepted / diagnosed | 2,514 / 82 | 2,560 / 36 |
| Newly rejected GCC-accepted raw / preprocessed inputs | — | 0 / 0 |
| Crashes, timeouts and process failures | 0 | 0 |

The first comparison exposed five dependent return-conversion false positives:
`compile/pr37669.c`, `compile/pr38343-2.c`, `compile/pr46360.c`,
`compile/pr65873.c` and `execute/20030323-1.c`. Their pointer-returning GNU
intrinsics (`__builtin_strdup`, `__builtin_stpcpy`, `__builtin_strncpy`,
`__builtin___memcpy_chk`, `__builtin_return_address`) had been assigned invented
implicit-int results. Opaque intrinsic signatures fix those return diagnostics;
reduced positive regressions retain the behavior, and a genuine integer-to-pointer
return still diagnoses. Clang confirms the pointer returns; the unreduced GCC
sources also include a GCC-only va-arg-pack intrinsic and an old-style `main`
spelling that this Clang rejects independently. The final complete survey has no
new GCC-accepted rejections. The 36 remaining preprocessed rejections already
occurred in Stage 2 and are outside this stage's new statement/function rules.
Evidence is retained in `target/survey-stage2`, `target/survey-stage3` (initial
triage), `target/survey-stage3-cli`, and `target/sema3-final-triage.json`.

## Freestanding resources and intrinsic boundary

Embedded freestanding headers and reserved target-description macros are now
available through the ordinary preprocessing pipeline. The implementation and
mode decisions are in [language-standards.md](language-standards.md). Varargs
operations retain typed GNU builtin syntax; semantic analysis resolves
`__builtin_va_list` as an array of one opaque complete SysV record (24 bytes,
alignment 8) on Linux, and as `char *` on Windows. Ordinary parameter adjustment
and array decay apply; Windows operands must be modifiable lvalues. Intrinsics
check va-list operands, complete object result types for `va_arg`, and variadic
function context for `va_start`; `va_start`, `va_end` and `va_copy` return void.
`offsetof` resolves field/index paths iteratively and retains a `size_t` ICE.
No varargs instruction lowering, runtime pairing or argument-availability
checks are implied. `FLT_ROUNDS` describes the default round-to-nearest state;
observing dynamic rounding-state changes remains backend work.

The shared `tests/fixtures/freestanding/conformance.c` probe checks every
header, ABI layouts, integer limits and constant helpers in bcc and Linux-target
Clang. Strict C11 validates portable integer checks; GNU17 additionally validates
floating-value comparisons (Clang folds these as an extension to ICE rules).
Every emitted target macro matches the pinned Clang `-dM -E` definition exactly,
and CLI tests compare expanded values with live Clang in every language mode.
Allocation coverage exercises all resources and invalid varargs paths.

The raw GCC torture comparison with `target/survey-stage3-final/results.json`
accepts 3,565 of 3,878 sources (448 newly accepted, two newly rejected),
with no crashes or timeouts. GCC C99 pedantic acceptance is unchanged at 2,874;
bcc accepts 2,757 of those, up from 2,352, with no newly rejected strict-valid
sources. Header-free preprocessed acceptance rises from 2,560 to 2,565.

Both new raw rejections are independently GCC GNU17-valid and expose the
existing lack of GNU global register variables when `__x86_64__` now selects
the architecture-specific branch:

| Source | Triage |
| --- | --- |
| `compile/20041119-1.c` | File-scope `register unsigned int reg __asm("r14")`; GCC GNU17 accepts, Clang Linux rejects the unsuitable global register, bcc reports file-scope register storage. |
| `execute/pr51447.c` | File-scope `register void *ptr asm("rbx")`; GCC GNU17 accepts, Clang rejects the register and nested function, bcc reports file-scope register storage. |

These are documented GNU-extension gaps, not reasons to hide the target's
architecture macros. The semantic-review work owns broader declaration rules;
this change does not alter global-register semantics. Full evidence, including
per-file logs, delta lists and independent GNU-mode triage, is retained under
`target/survey-freestanding/`.


## Target-selection verification (2026-10-09)

The pinned Clang 23.1.1 accepts the shared C11 target probe for all four
canonical triples. bcc accepts the same probe, with direct Rust checks for
canonical typedef/literal types, bit offsets, UTF-16 surrogate values and
long-double precision. `_Generic` gained semantic selection in the
binary128/type-generic work documented below. Exact
macro comparisons pass for all four triples in both ISO C11 and GNU C17,
minus the 139 individually documented exclusions in language-standards.md.
Aliases and invalid/missing CLI values are covered. No existing snapshot was
changed, and every definition in the original 163-macro fixture is preserved.
The scalar/layout/macro oracle is Clang's freestanding resource contract;
this does not claim integration with installed glibc, musl, MinGW or UCRT.

Canonical checks passed unmodified with `CARGO_BUILD_JOBS=8`: all-target tests
(977 tests across their binaries), allocation counting (16 tests), nightly
format checking, both all-target clippy commands with `-D warnings`, and
`git diff --check`. The plain CLI build was restored after the feature test;
the benchmarking feature's executable is intentionally a benchmark loop.
Complete output is retained in `target/target-*.log` and
`target/TARGET_VALIDATION.md`.

The requested default-target survey ran over all 3,878 sources using the
unmodified command/harness and baseline `target/survey-r2/run/results.json`.
Its exact no-change requirement is **not met**, because it conflicts with the
new target-macro contract:

- Raw acceptance changes from 3,598 to 3,581; diagnostics change from 280 to
  297. The 17 affected `execute/builtins/*-chk-lib.c` sources (including
  `builtins/lib/chk.c`) now enter `#ifdef __unix__` and include `sys/types.h`,
  which this freestanding resource set does not provide.
- `execute/memchr-1.c` stays accepted but loses two undefined-macro warnings
  because `__WCHAR_WIDTH__` is now defined. Raw inputs with warnings change
  from 91 to 90.
- All 2,596 header-free preprocessed results, including diagnostic/warning
  counts, are identical: 2,588 accepted, eight diagnosed. GCC C99 acceptance
  remains 2,874 with zero timeouts. All other raw results are identical.
- A source wrapper that undefines only `__unix__` for the 17 includes, or only
  `__WCHAR_WIDTH__` for memchr, reproduces each baseline status, error count,
  warning count and first error. This isolates every delta to new macros.

The complete per-file comparison and control evidence are in
`target/survey-target/comparison.json` and `target/survey-target/source-controls/`.
The survey baseline and harness were left unchanged. Hiding required macros,
inventing a partial libc `sys/types.h`, or weakening the survey would not
resolve this conflict within the target layer. Hosted include integration is
owned by the separate branch and remains to be validated after merging.

Review decisions: target selection does not imply syntax-extension flags;
MSVC enums use Clang's 32-bit int/truncation rule; Microsoft bit-field rules
apply to both Windows targets; the native x87 bridge saves/restores precision
control on Windows worker threads. Packed/aligned attributes, pragma-pack,
encoded u/U literal semantic types, target instruction lowering and a portable
software implementation of extended floating arithmetic remain existing gaps.
No resource header, hosted-mode or compiler-identity implementation was changed.

## GNU 128-bit integers (2026-10-09)

The target scalar graph now includes signed and unsigned `__int128`, each
16 bytes with alignment 16 on Linux GNU, Linux musl, MinGW and MSVC x86-64.
Rank is above `long long`; integer promotions, usual arithmetic conversions,
assignment/cast/Boolean/pointer conversions, and implementation-defined
integer bit-fields use the shared scalar rules (C99 §6.3.1.1-3, pp. 42-43;
PDF pp. 54-55; §6.3.1.8, pp. 44-45; PDF pp. 56-57;
§6.7.2.1p4, p. 101; PDF p. 113). Clang probes confirm that signed/unsigned
128-bit fields of width below 32 promote to int; at width 32 the result is
int/unsigned int respectively; wider fields retain the 128-bit base type.

The parser seeds `__int128_t`/`__uint128_t` as reserved builtin typedef names,
using the same header-independent seam as `__builtin_va_list`; semantic
resolution maps them to canonical scalars. They do not enter the macro dump.
`__SIZEOF_INT128__` 16 is enabled in all eight target macro snapshots and
removed from the exclusion generator, table, and documentation. The macro
oracle compares these snapshots with the pinned Clang for each triple/mode.
There is no 128-bit integer literal suffix or new literal candidate, and
`intmax_t`/`uintmax_t` and `#if` remain 64-bit.

Decision: constant representation is a 128-bit two's-complement pattern plus
width/signedness, without enlarging the retained record or allocating a wider
number. The `i128` field is interpreted as signed only for signed values;
unsigned operations explicitly reinterpret it as `u128`. Masks use a right
shift of `u128::MAX`, never a shift by 128. Checked mathematical accessors
protect array bounds, designators, offsets and enum ranges. Display uses
unsigned decimal for the full unsigned range, including conversion to floating
constants. Signed arithmetic checks overflow; unsigned arithmetic wraps.
Shifts validate the mathematical count before shifting, signed right shifts
are arithmetic, and GNU sign-bit left shifts keep the existing extension
policy. Both signed minimum / -1 and signed minimum % -1 are exceptional,
as are division by zero and signed minimum negation. Floating-to-integer
conversion accepts the unsigned high half and signed minimum, while rejecting
out-of-range values. Integer-to-pointer constants truncate to pointer width.
Switch interval ordering uses a sign-biased key for unsigned patterns, so
ranges crossing bit 127 are ordered and overlapping cases diagnosed correctly.

Decision: retain the existing enumeration ABI ceiling of 64 bits, even when
an ICE computes a 128-bit value. Wider enum values get `EnumeratorRange` with
no dependent cascade. This is an implementation boundary, not a claim that
all GCC/Clang wide-enum extensions are modeled; pinned Clang itself warns and
truncates an unsigned 128-bit maximum enumerator to unsigned long long.

Known gap: GNU `mode`/`__mode__` attributes (QI/HI/SI/DI/TI/word/pointer) remain
opaque balanced tokens and make affected types unavailable, just like other
unmodeled representation attributes. Modeling them cleanly requires an
attribute semantic layer that distinguishes names, arguments, placement and
conflicts; this change does not add an ad hoc token scan. The MinGW fallback
`typedef int __int128 __attribute__((__mode__(TI)));` is still invalid when
`__SIZEOF_INT128__` is manually undefined: `__int128` is already a keyword,
and pinned Clang rejects that exact fallback too. Normal MinGW inclusion
avoids the branch with the now-correct predefined size macro. No packed/aligned,
pragma-pack, vector, atomic, backend or code-generation support is claimed.

`tests/fixtures/targets/int128.c` is shared by semantic unit tests, CLI tests,
allocation coverage, and pinned Clang `--target=<triple> -fsyntax-only` checks.
It asserts scalar/struct/union sizes, alignments and offsets, target-specific
bit-field storage, full-width arithmetic, Boolean conversion and floating casts.
Rust tests additionally inspect canonical types, ranks, bit-field promotion,
all shift counts 64-127, signed/unsigned limits, narrowing and switch ranges.
The three `sema-int128-*` goldens cover overflow/exceptional arithmetic,
bit-field/bound/enum constraints, duplicate high-half cases and pedantic policy,
with following declarations retained. Survey and canonical validation evidence
is recorded below.

### Int128 validation and survey evidence

All six canonical commands passed unmodified with `CARGO_BUILD_JOBS=8`:
`cargo test --all-targets` (998 tests),
`cargo test --features benchmarking-internals --test allocation_count`
(18 tests, including valid/invalid int128 paths with zero global allocations),
`cargo +nightly fmt --check`, both all-target clippy commands with
`-D warnings`, and `git diff --check`. The plain executable was restored with
`cargo build --bin bcc-rust` before both surveys. Verbatim results/full logs
are in `target/INT128_CHECKS.md` and `target/int128-check-*.log`.
Clang accepts `tests/fixtures/targets/int128.c` using each canonical triple
and `-std=c11 -fsyntax-only`; the target macro regeneration/equality checks
match all four triples in both modes with 138 documented exclusions.

The requested libc survey command completed 440 individual translation units
plus eight combined probes; all 448 rows match the supplied `targeted` baseline
by identity. There are zero newly accepted or newly rejected headers. MinGW
GNU17 remains 7/58 Clang-accepted headers, and C17 remains 6/28. The 34 GNU17
headers formerly stopped by the `int __int128` fallback now get past it and
stop at `_mingw.h:580`, `void __cdecl __debugbreak(void);`. This is an existing
calling-convention keyword gate, independent of integer support: a standalone
probe reproduces the error, and `-fms-extensions` makes that probe pass, as does
pinned Clang. The requested MinGW survey arguments intentionally lack that
flag; the command was not changed to inflate acceptance. The other libc
configurations retain their previous accepted counts and first errors.

Current MinGW GNU17 top first errors:

| Count | First error |
| ---: | --- |
| 34 | Expected declarator punctuation before `__debugbreak` (`__cdecl` gate). |
| 13 | Expected `)` to close `defined(`, found `##`. |
| 2 | Cannot find `mm_malloc.h`. |
| 1 | Cannot find `stdatomic.h`. |
| 1 | Cannot find `tgmath.h`. |

MinGW C17 still has 20 VARARGS-not-implemented first errors, plus the two missing
standard headers. Evidence and exact deltas are in
`target/libc-survey/int128/results.json`, `target/int128-libc-survey.log` and
`target/int128-mingw-cdecl-triage.json`. These results expose the next blocker;
they do not claim an increase in accepted libc headers.

The GCC 15.2 torture survey compares 3,878 files with `target/survey-target`:
raw acceptance is 3,581 -> 3,584 (+3), and the 2,596 header-free GCC-C99-valid
preprocessed inputs improve from 2,588 -> 2,592 (+4). The three bit-field files
`compile/bitfield-1.c`, `compile/bitfield-endian-1.c` and
`compile/bitfield-endian-2.c` improve in both forms; `execute/pr98474.c` additionally
improves after preprocessing. All four formerly had unknown `__uint128_t`.
There are zero newly rejected inputs (including GCC-valid inputs), crashes,
process failures or timeouts. GCC reference classifications are unchanged.
The cached corpus was copied into this worktree before running the survey;
all generated sources, logs and evidence stayed under this worktree's target/.
Exact comparison: `target/int128-gcc-comparison.json`; full survey:
`target/survey-int128/results.json`. Ordered exact-file commit partitions are
in `target/INT128_COMMITS.md`; no commits or pushes were made.

## C11 atomics (2026-10-09)

`builtins/atomics.rs` owns the type-generic intrinsic classification and checking.
`TypeKind::Atomic(TypeId)` preserves identity independently of cv/restrict
qualifiers. Eligibility is checked after the work stack resolves the operand
type. Compatibility descends through atomic nodes with explicit continuations.
Atomic object layout follows the pinned Clang's default x86-64 targets:
sizes up to 16 bytes round up to a power of two with at least that alignment;
larger objects keep the underlying layout. No instructions or runtime
synchronization are emitted.

The Clang C11, GNU atomic and legacy sync builtins share argument checking but
retain their distinct pointer contracts and arities. C11 fetch-add/sub accept
atomic integer, pointer and float/double values; bitwise fetches require
integers and min/max accept integers or float/double. GNU scalar forms exclude
atomic pointees; GNU generic forms accept complete ordinary object types.
Legacy sync forms accept integer/pointer objects and their ignored variadic
arguments. Memory-order constants are checked where Clang checks them, with
structured warning diagnostics suppressed in system headers. Nonconstant
orders are accepted. Lock-free queries preserve Clang's distinction between
compile-time `always_lock_free` and runtime queries that cannot be folded.

`generic.rs` selects a compatible association or default and propagates the
selected expression. The existing integer evaluator now consumes that result
without evaluating the controlling expression or unselected associations.
Atomic casts remain non-ICEs; atomic size/alignment assertions are evaluated.
Unit tests check type identities and every modeled call's retained type.

The embedded header is adapted from the pinned Clang header with its
Apache-2.0 WITH LLVM-exception license retained. `#pragma clang deprecated`
single-name markers supply C17 `ATOMIC_VAR_INIT` warnings, and are cleared on
undefinition or replacement. C23 removes that macro and adds char8 atomics.
The installed MSVC 14.44 toolchain supplies `stdatomic.h`, which delegates in C
to `vcruntime_c11_stdatomic.h` and requires C11 with atomics enabled. Despite
that newer C implementation, the pinned Clang resource header still bypasses
the MSVC header in C mode, so bcc does too. The Windows SDK UCRT directory
itself has no competing `stdatomic.h` in this installation.

The shared target probe exercises C11/C17/C23 for all four triples, with
aggregate/scalar layout assertions, `_Generic` result checks, pointer/floating
fetches and all three builtin families. Allocation coverage includes the
header, type construction, calls, generic selection and every golden diagnostic.

The `target/libc-survey/atomic/results.json` comparison with `gnuc` has 448
shared rows: **8 newly accepted, 0 newly rejected**. `stdatomic.h` is newly
accepted for glibc, musl and MinGW in C17/GNU17; musl's two combined standard
header units also become accepted. MSVC's two `stdatomic.h` rows remain accepted.
The remaining first errors are glibc's unsupported `<tgmath.h>` type
combination, MinGW's missing `<tgmath.h>` and 13 MinGW headers needing
`<x86intrin.h>`. Those sibling features are outside this change.

## Binary128 and type-generic math (2026-10-09)

The scalar graph includes real and complex IEEE binary128 with arithmetic
rank above long double. Explicit `__float128` declarations are accepted on
Linux GNU, Linux musl and MinGW (16-byte size/alignment; complex 32/16), and
rejected on MSVC. Clang nevertheless accepts `q` literals and a `typeof`
type derived from them on MSVC; bcc preserves that distinction. The target
macros mirror the pinned Clang exactly: `__SIZEOF_FLOAT128__` on the GNU
triples, `__FLOAT128__` on Linux, no `__FLT128_*__` inventory and no MSVC
capability advertisement. GCC 4.2.1 identity remains unchanged (bcc later also
claimed Clang 23.1.1).

Native `_Float128` and `f128`/`F128` literals are deliberately not added:
Clang 23.1.1 rejects them in every tested mode (C11/C17/GNU17/C23/GNU23).
The reachable glibc path supplies `_Float32`, `_Float64`, `_Float32x` and
`_Float64x` as typedefs of the existing standard types. A private embedded
`bits/floatn.h` uses `include_next` and adjusts glibc's old-GCC binary128
capability decision, providing its `_Float128` and complex typedefs, suffix
macro and old-compiler builtin aliases. (Since 2026-10-15 bcc claims Clang,
glibc's own `bits/floatn.h` takes its Clang path and the bridge is gone; see
[language-standards.md](language-standards.md).) System headers stay read-only.
GNU-source math and stdlib probes cover quad sqrt/pow/fabs, complex sin,
`strtof128`, binary128 infinity/NaN initializers, fabs/copy-sign builtins,
and the standard float/double/long-double selections. Clang accepts the
`f128` builtin names and rejects the old GCC `q` builtin names; the bridge
keeps the native names for fabs and copy-sign. Their binary128 results
retain constant eligibility and, since 2026-10-27, fold to their bits. The bridge
requires ordinary resource-before-libc search order; explicit earlier
`-isystem` directories can bypass it.

`binary128.rs` converts literals without any host float: retain all digits
in arena-backed base-2^32 integers, represent decimal input as a rational
scaled by powers of two/five, and divide/round once at 113 significand bits
(or the fixed subnormal quantum 2^-16494). Ties round to even. Zero, the
minimum subnormal, half-ULP boundaries, maximum finite value, overflow and
underflow have bit-exact unit coverage. An independent batch of 250 decimal
and 100 hexadecimal literals matches Clang IR constant bits exactly. Token storage remains packed at the
existing alignment and all compiler allocation stays in arenas.

This first implemented a limited constant-evaluation fallback in which
binary128 arithmetic, comparisons and casts were not numerically folded.
Since 2026-10-27 they fold exactly; see
[Binary128 arithmetic and folding](#binary128-arithmetic-and-folding-2026-10-27).
The x87 helper and Rust's unstable native `f128` are still not used.

GNU `typeof` preserves operand type without array/function decay;
`typeof_unqual` removes top qualifiers, qualifiers carried by array elements and
a top-level atomic wrapper (C23 §6.7.3.6p5). `__builtin_types_compatible_p`
ignores the same top-level and array-element qualifiers, `__builtin_choose_expr` requires an ICE and transfers the selected
expression's type/lvalue/constant eligibility, and `_Generic` checks distinct
complete non-variably-modified association types and selects the matching or
default expression. `__builtin_classify_type` accepts one expression (also
through a parenthesized name) and folds Clang's integer/bool/pointer/real/
complex/record classes without evaluating it. Real/imaginary components
preserve complex lvalues, qualifiers and static-address eligibility; a real
operand's imaginary part is zero but keeps the operand's constant-expression
restrictions. Selections record the selected operand, so address constants,
GNU-folded address differences and vector-lane address restrictions survive
`_Generic` and `__builtin_choose_expr`. A failed choose condition suppresses the
dependent ICE diagnostic, and math builtin dispatch yields to a shadowing
declaration. The ordinary explicit work stack visits all syntax operands.

The reachable old-GCC glibc `tgmath.h` path needs these primitives rather than
`__builtin_tgmath`, which the pinned Clang rejects. The embedded LLVM 23.1.1
resource `tgmath.h` now exercises arithmetic promotion overloads, real/complex
selection and an unavailable variadic fallback. Resource-header regressions
compare C17, GNU17 and C23 on all four targets against pinned Clang. Its
binary128 calls remain ambiguous in both compilers because the resource
header does not declare a binary128 promotion overload.
Overload semantic identities remain separate from emitted ABI names. A final
source-order reachability pass assigns anonymous and repeated local tag ordinals
at definition signatures and emitted references, skipping unused declarations
and discarded static bodies. Eager external bodies interleave with signatures;
reachable internal bodies and alias targets follow deferred traversal. Alias
requests retain stable semantic identities, then resolve their strings against
the finalized emitted names, including chains through overloaded aliases.
ELF/MinGW use Itanium names, while MSVC uses Clang's Microsoft C linkage names,
including shared name/argument backreferences and sparse written function-type
metadata for nested parameter qualifiers and array adjustment. This metadata
follows declarators and typedef bindings without changing canonical type
identity. Bidirectional BCC/Clang multi-TU regressions compile and link all four
targets and execute on a native host. Unique `enable_if` functions use Clang's
ABI spelling, including plain C names for unmarked functions. Microsoft names
omit enable predicates; unmarked C names likewise cannot distinguish predicates.
Only actual symbol collisions use distinct private semantic names to retain
both bodies. Clang cannot represent those colliding APIs interoperably. Its
pinned Microsoft mangler also crashes for anonymous records introduced only in
a prototype; bcc uses a deterministic private spelling for that unshareable type.
The implementation also repairs the glibc macro pattern `cast function ##
f128`: a multi-token paste operand is pasted at its final token before its
prefix is rescanned, protected by a reduced preprocessor regression.

Diagnostics cover unsupported target spellings, extension policy and
suppression, literal ranges, unsupported suffixes, invalid generic selections
and non-ICE choose conditions. The shared Clang/bcc target fixture uses actual
`_Static_assert` and `_Generic` evaluation on all four triples; GNU-source
glibc integration is checked in both C17 and GNU17 when the sysroot is present.
Allocation coverage includes exact conversion, unfolded arithmetic and error
paths.

## GNU vectors and x86 SIMD resources (2026-10-09)

The canonical type graph now retains a vector's arithmetic element, lane count
and alignment. `vector_size` accepts integer/real scalar elements and positive
multiples of their size. Clang also accepts non-power-of-two lane counts: their
object size and natural alignment round to a power of two, while their lane
count remains unchanged. Explicit `aligned(N)` and bare `__aligned__` on vector
types override alignment; `may_alias`, `target` and `min_vector_width` parse and
leave type identity intact. These contracts extend C99; the primary references
are [GCC Vector Extensions](https://gcc.gnu.org/onlinedocs/gcc/Vector-Extensions.html)
and [Clang Vectors and Extended Vectors](https://clang.llvm.org/docs/LanguageExtensions.html#vectors-and-extended-vectors).

Vectors support function parameters/results, arrays/records, brace
initialization, lvalue subscripting, casts between equal-bit-width vectors, unary arithmetic and
integer complement, element-wise arithmetic/bitwise/shifts/comparisons, and
compound assignments. Comparison masks contain signed integers of each lane's
width and natural alignment. The conversions between vectors, the scalar
operands that splat, increments, vector element addresses and `?:` follow the
claimed identity's compiler (2026-10-29; language-standards.md, "GNU vector
values"): the Clang identities use Clang's default lax vector conversions,
under which vectors with equal bit widths convert implicitly, including mixed
element types, and a scalar as large as the vector reinterprets its bits; the
GCC identity accepts only compatible lane types, except for a comparison's
opaque mask (`ExpressionInfo::opaque_vector`). Padded object size alone does
not make three-lane and four-lane vectors convertible. Logical operators and
vector conditions are rejected in C. The operators record their operands'
lvalue conversions, so lowering reads them as any other operand.

Vector operands may be discarded with a void cast, selected by a scalar
conditional with compatible vector alternatives, and copied by a single braced
initializer. Binary128 scalars splat at 113-bit precision without passing
constants through long double; complex elements are rejected. Integer-only
operators check both operands, and shifts require equal lane counts. Value
operations remove atomic wrappers while assignment checks preserve operand
categories. Attribute scanning skips argument identifiers. Builtins propagate
unknown operands without cascades and retain constraints through parenthesized
callees; two-operand shuffles preserve the first vector type, x86 immediates
convert to parameter types before constraint checks, and elementwise min/max
reject Boolean operands.

`__builtin_shufflevector`, `__builtin_convertvector`, `__builtin_bit_cast` and
the overloaded elementwise/nontemporal builtins used by the resources have
operand-dependent typing. The generated registry shard `src/builtins/x86.rs` declares 384 x86 builtins (two population-count calls merge into scalar descriptors) from
canonical Clang call signatures, with constant-operand positions and immediate
ranges (including gather scale choices). `scripts/generate_x86_builtins.py`
derives the catalog from names called by the shipped headers, queries Clang's
AST with discovery calls, independently probes constant arguments and ranges,
and compiles a valid signature assertion/call for every entry on all four
supported targets. This avoids handwritten per-instruction semantic branches
and does not need the missing Clang builtin definition sources.

The embedded resources adapt Clang 23.1.1's 3DNow, AES/PCLMUL, AVX/AVX2,
population-count, CPUID and MSVC intrin/intrin0/ADC headers, retaining their
Apache-2.0 WITH LLVM-exception notices; the MMX through SSE4.2 and CRC32
headers are bcc's own plain-C implementations since 2026-10-30
(language-standards.md, "x86 intrinsic headers"). The adaptations remove
half/bfloat typedefs, omit Clang module-building conditions, spell GNU asm
unambiguously when MS extensions are enabled, and give MSVC inline forward
declarations the linkage of their definitions. bcc's umbrella
headers include this supported subset. Baseline predefined features remain
x86-64/SSE2; target-attributed bodies and AVX/AVX2 calls are checked without
backend feature gating, matching Clang's syntax-only acceptance. No instruction
selection or execution is promised. MSVC intrinsic resources forward to the
libc on non-MSVC targets through include_next. Twenty-eight MSVC compiler-provided
interlocked and ISO volatile interfaces are declared with separately Clang-verified
signatures so replacing intrin0.h preserves the native C17 stdatomic.h path.
The prefetch builtin checks its pointer and optional constant operands.

Known boundaries: AVX-512, AMX, newer x86 instruction families, _Float16/bfloat
vector typedefs and ext_vector_type are not shipped. `vector_size` arguments
are parsed and analyzed as integer constant expressions, as `aligned` ones are
(2026-10-29); the iterative integer-literal/enum/arithmetic reducer remains for
an argument analysis did not keep.
GNU alignment operands use semantic constant evaluation; declaration alignment
on pointers and arrays does not change their pointee or element type.
sizeof/alignof vectors and constant scalar lane initializers evaluate normally,
and a vector compound literal initializes a static vector as a record literal
initializes a record; vector arithmetic/shuffles/casts do not retain lane
constants, so their results are not folded in static initializers or
subsequent subscripting. This is a
constant-evaluation gap, not an opaque type-checking fallback.

The final libc survey in `target/libc-survey/vector/results.json` compares 448
rows with the `gnuc` baseline: zero newly accepted and zero newly rejected
headers. All thirteen MinGW missing `x86intrin.h` first errors clear, exposing
later failures: twelve reach the anonymous-union member parser at
`objidl.h:9984`, and `intrin.h` reaches the unmodeled GNU atomic pointer return
at `psdk_inc/intrin-impl.h:1737`. The MSVC C17 `stdatomic.h` and combined-header
paths remain accepted.

## MinGW Windows header compatibility

Type-only record declarations are accepted with Clang's
`declaration does not declare anything` warning, promoted to an error by
`-pedantic-errors`. Tagged records, enums, bare typedefs and scalars introduce
no member storage or promoted names. Untagged definitions remain C11 anonymous
members; tagged and typedef record members require the explicitly enabled MS
anonymous-structures feature. This clears `objidl.h:9984` and the two typedef
declarations at `mstcpip.h:265-266` without editing MinGW headers.

GNU `extern inline` declarations with `gnu_inline` (or GNU89 inline semantics)
permit a later static declaration or replacement definition, as Clang's
`canRedefineFunction` does. Type compatibility still applies, both bodies are
checked, and an ordinary replacement definition ends the redefinition
permission. GNU inline bodies are excluded from the C99 inline-definition
restrictions. This resolves MinGW's external `__cpuidex` followed by the
resource `cpuid.h` static definition; Clang includes both definitions too.

`CompilerConfiguration::gnu89_inline()` now owns the effective emission mode:
GNU89 before C99, C99 from C99 on, overridden by `-f[no-]gnu89-inline`.
GNU extern-inline bodies with external linkage are retained as
`DefinitionKind::Inline` immediately, per body, so a later ordinary declaration
cannot promote them to external definitions. Plain GNU inline bodies are
`DefinitionKind::Function`. C99 inline-only classification still waits for all
file-scope declarations; a declaration with `extern` or without `inline`
provides the external body. The per-function `gnu_inline` attribute overrides
the global mode. Lowering consumes these retained facts for both interpreter
and LLVM emission; neither backend independently interprets syntax or flags.
C99 §6.7.4p6-7 (pp. 112-113; PDF pp. 124-125) and §6.9p5 (p. 140;
PDF p. 152); GNU extension: [GCC Inline](https://gcc.gnu.org/onlinedocs/gcc/Inline.html).

`gnu_inline` is retained only from a declaration that itself specifies inline
and precedes a unique function body, matching Clang's ignored-attribute rules.
A previously valid attribute can still be inherited by later declarations.
GNU extern-inline bodies that inherit internal linkage satisfy the required
definition check (C99 §6.9p3), while retaining Clang's permission to replace
the body. The regressions in
`src/translation_phases/semantic_analysis/tests/mingw_inline.rs` cover these cases and the
duplicate-definition and linkage errors from invalid or late attributes.

All four x86-64 targets now advertise Clang's baseline `__MMX__`, `__SSE__`,
`__SSE2__`, `__SSE_MATH__` and `__SSE2_MATH__` macros. The previously excluded
macros selected MinGW's fallback union typedefs for `__m64` and the `__m128`
family even after loading the vector resource headers. These were genuinely
different types, so typedef identity and linkage diagnostics are not weakened.
The restored macros describe front-end feature support, without code generation.

The `mingw` survey compares 448 rows against `vector-stacked`: 13 newly accepted
GNU17 MinGW headers, zero newly rejected headers in either mode. Individual
MinGW coverage is 57/58 Clang-accepted headers in GNU17 and 27/28 in the C17
standard-header subset. Separate probes accept all 13 affected Windows and
intrinsic headers in both modes. That survey predates the embedded `tgmath.h`
and arithmetic/complex overload-selection implementation described above; its
remaining-header counts are historical rather than a current implementation
limit.


### Common GCC scalar builtin coverage (2026-10-12)

The neutral registry in `src/builtins.rs` owns fixed GCC scalar signatures,
target-dependent parameter widths, fixed-width type identities, operand rules,
constant constraints and operation/effect identities. `builtins/common.rs`
checks these descriptors, with dedicated overflow and floating handlers and
conservative constant/object-size folds. Lowering consumes checked instances.
`GnuBuiltins` reports these GNU-only calls through the common extension policy; prefetch now belongs to this family rather than vector
builtins. Statement expressions retain the final expression statement's converted
value type but never discard the block's effects by folding its tail. New focused
semantic tests exercise signatures, rejected arities and types, ICE overflow
predicates, and denied-extension diagnostics. See the GCC intrinsic contract
section in [middle-end.md](middle-end.md) for conservative decisions and IR
semantics. Unmodeled names still retain opaque types and bounded refusal.

### PR #41 round-1 corrections (2026-10-13)

Intrinsic typing now uses the resolved binding's implementation-origin flag.
Every user object, function, typedef or enumerator declaration suppresses named
intrinsic dispatch; implementation-created intrinsic bindings remain distinct
from C89 implicit ordinary function declarations. This also covers vector,
atomic, binary128 and x86 immediate checks. Expression-only varargs spellings
(`__builtin_va_start`, `__builtin_va_end`, `__builtin_va_copy`) are ordinary
identifier calls and share the header operand checker. `__builtin_va_arg`
retains its reserved type-operand grammar, matching the bundled Clang probe.
C99 6.2.1p4 (printed pp. 29-30, PDF pp. 41-42) governs shadowing.

Unbound plain `alloca` is recognized only in GNU modes. Every user declaration
of that name, including a compatible prototype, definition or assembler label,
uses the ordinary-call path. The reserved `__builtin_alloca` remains available
in strict modes when unshadowed. Hosted mode alone enables implicit ordinary
library prototypes; explicit `__builtin_` library aliases keep their GCC
contract in freestanding mode too. C99 5.1.2.1p1 (printed p. 11, PDF p. 23)
and [GCC Library Builtins](https://gcc.gnu.org/onlinedocs/gcc/Library-Builtins.html)
bound these environment and naming choices.

Mode-selected GNU89 extern-inline bodies use the existing target emission rule:
MSVC retains them; Windows GNU and Linux omit them. Explicit `gnu_inline`
still omits them on all three targets, as independently checked against Clang
for GNU89 and C99 with `-fgnu89-inline`. The MSVC body uses the same IR emission
contract already used for that target's C99 inline functions. See
[GCC Inline](https://gcc.gnu.org/onlinedocs/gcc/Inline.html) and C99 6.7.4p6
(printed pp. 112-113, PDF pp. 124-125).

### PR #41 round-2 corrections (2026-10-13)

The scalar builtin execution table now covers conversion-changing operands
for all 18 fixed-signature overflow builtins: signed/unsigned add, subtract
and multiply at int, long and long-long widths. Volatile inputs keep runtime
conversion paths observable, while a literal uadd case checks truncation of
0x100000000ULL to unsigned int before adding one. Long-width probes adapt to
LP64 and LLP64. Each assertion checks the overflow flag and stored value.
The contract is [GCC Integer Overflow Builtins](https://gcc.gnu.org/onlinedocs/gcc/Integer-Overflow-Builtins.html).

A mixed switch combines ordinary labels, an inclusive 10 ... 20 range and
default, checking both endpoints, adjacent values, an ordinary case falling
through into the range body, and another falling through into default.
Both coverage programs share the existing pre/post-ABI interpreter stages,
bcc optimization settings and four native LLVM arms, including the optional
Linux native runner. Bundled Clang independently accepts and executes both
programs at -O0 and -O2.
The new cases also pass in all interpreter stages on Linux GNU and Windows
GNU and all four Windows native arms; no overflow or switch implementation
change was needed. Linux native execution was skipped because WSL is
unavailable in this environment.

Validation passed: all-target tests, feature-enabled allocation counting
(26 tests), nightly format checking, all-target Clippy in debug, release and
benchmarking-internals configurations with -D warnings, and git diff --check.
The final all-target run includes the backward jump into a closed sibling
expression regression. The plain CLI was rebuilt after feature-enabled checks.

### PR #41 round-5 constant-argument audit (2026-10-13)

Object-size modes now convert their ICE value to the target's `int` before
checking 0 through 3. Both object-size spellings fold from that converted
mode; lowering consumes the retained folded result instead of inspecting the
original argument again. Signed narrowing uses the existing target integer
truncation/sign-extension rule. The red semantic regression rejected
4294967296ULL before this repair. Accepted and rejected wide constants are
covered on all four targets, including unsigned 128-bit high-half values.
The execution table covers all four converted modes in both spellings before
and after optimization/ABI lowering and in the native arms. The reference
program passes bundled Clang at O0/O2, with its expected conversion warnings.
A query whose operand names no object semantic analysis can see (a pointer
parameter, say), and whose evaluation could not do anything GCC's
unevaluated operand would not (`deferrable_operand`: no side effects, reads
through pointers, atomic or volatile reads, calls, or variably modified
types, whose bounds a cast or `sizeof` evaluates), is no longer folded to the unknown answer in a function:
`ObjectSize::Deferred` makes it a non-constant expression, as in Clang, and
lowering emits an IR `object_size` that the middle end answers after
inlining (`middle-end.md`, "Object sizes"); it records the pointer
parameter its operand is computed from by pointer arithmetic and casts
alone, if any. Direct calls also retain, per pointer argument, the
closest-subobject size it names or that parameter
(`FunctionExtensions::subobject_arguments`), and assignments and increments
record the parameters they write (`written_parameters`), from which lowering
decides which subobject hints hold.
Under GCC's rules semantic analysis also retains, for each `&` of a member
and each decay of a member array or of an element of an array of arrays,
the closest subobject GCC's `addr_object_size` would find there
(`FunctionExtensions::subobject_extents`, `object_sizes/subobjects.rs`):
its size, the complete object for a flexible trailing array, or unknown.
It answers a mode 1 or 3 query of an address formed from a declared object
itself, defers the others when optimizing (setting `hints_subobjects`,
which makes lowering emit those facts as `subobject` hints), and without
optimization answers them as GCC's `-O0` does (`middle-end.md`,
"Subobjects under GCC's rules"). Members record their
`strict_flex_array (N)` level by record and name (`member_flex_levels`).
See [GCC Object Size Checking](https://gcc.gnu.org/onlinedocs/gcc/Object-Size-Checking.html)
and C99 6.5.2.2p7 (printed p. 72, PDF p. 84), 6.3.1.3p1-3
(printed p. 43, PDF p. 55).

The audit also found the fixed `size_t` alignment parameter was checked before
conversion. It now shares the converted-integer checker: 128-bit values that
convert to 16 are valid; values that convert to zero or three remain invalid.
Its optional offset accepts runtime values and has no immediate range check;
lowering already evaluates its recorded conversion and effects. Installed GCC
accepts and executes the wide-alignment program at O0/O2. Bundled Clang instead
checks the original alignment and rejects it; this repair follows the task's
specified parameter-conversion rule and the fixed GCC signature. See
[GCC Other Builtins](https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html).

The remaining audited paths need no narrowing repair:

- Prefetch rw/locality follow `...`, with no fixed `int` parameter. Checking
  their original wide ICE value is intentional; implicit narrowing would
  wrongly accept 4294967296ULL as rw or 4294967299ULL as locality. Bundled
  Clang rejects both. New audit regressions retain those constraints.
- Expect-with-probability already rounds to the parameter's `double` before
  checking its endpoints. Expect's other operands and fixed-signature bit,
  byte-swap, allocation and overflow inputs use recorded parameter conversions.
- Choose-expr tests ICE truth without an `int` parameter conversion; constant-p
  tests constantness without evaluating its operand. Wide nonzero conditions
  and wide constant queries are pinned by new audit assertions.
- Generic overflow operands retain their own types; overflow-p's third operand
  supplies a type/bit-field width, not a converted value. Existing fixed-signature
  overflow execution coverage checks conversions at int/long/long-long widths;
  new audit assertions distinguish wide and narrow predicate destinations.
- Va-start/end/copy validate list storage and va-arg validates a type operand;
  none has an integer/floating constant parameter. Offsetof indices and shuffle
  lanes have their own integer-expression constraints, not fixed `int` formals.
- X86 immediates already cast to the prototype parameter before range checking.
  Atomic lock-free size queries already cast to target `size_t` before folding.

The alloca coverage now pairs undeclared strict C99 rejection with GNU99
intrinsic lowering and strict C99 acceptance of reserved __builtin_alloca.
The strict test asserts the undeclared-identifier diagnostic and the pipeline's
UnitHasErrors refusal, on Linux GNU and Windows GNU targets. No binding change
was necessary. Bundled Clang rejects strict plain alloca and accepts the
reserved spelling; its GNU99 mode lowers plain alloca when the modern
implicit-function-declaration diagnostic is disabled.

Validation passed: `cargo test --all-targets` (1,604 library tests passed,
three existing ignores, and every integration target passed),
`cargo test --features benchmarking-internals --test allocation_count`
(26 tests), nightly formatting and format checking, all-target Clippy with
warnings denied in debug, release and benchmarking-internals configurations,
and `git diff --check`. Object-size and alignment regressions each failed
before their corresponding fix. A missing final newline in the new alloca
fixture was corrected before the successful full-suite rerun.
Linux native execution was skipped because WSL returned access denied; all
four target semantic checks and all interpreter stages on both targets passed.
The plain CLI was rebuilt after all feature-enabled checks. Shared LLVM
junctions were preserved, and nothing was staged or committed. Whole-file
commit groups are recorded in `target/commit-plan.md`.

### PR #41 round-6 review repairs (2026-10-13)

Reserved builtin identifiers acquire their semantic binding before expression
reduction, including inside compile-time selections. Bottom-up designation facts
retain the leaf and binding through parentheses, `__extension__`, `_Generic`
and `__builtin_choose_expr`. Scalar intrinsic dispatch uses that binding in both
semantic checking and lowering; user declarations and local function pointers
keep ordinary-call behavior. `CallFacts` retains directness once at the call site,
including all conservative indirect cases.

Intrinsic-only builtin designators outside a call now report Clang's "builtin
functions must be directly called" diagnostic instead of producing external
references. An arena-backed linear pass marks transparent child edges and
callee uses, then diagnoses the outermost invalid designator use. Library
builtin aliases retain addressability. See
[GCC Other Builtins](https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html)
and [Library Builtins](https://gcc.gnu.org/onlinedocs/gcc/Library-Builtins.html);
C99 6.5.1p5 (printed p. 69, PDF p. 81) preserves parenthesized designation.

Statement completion forwards the immediate ordinary, case/default, case-range
or attributed child's value-tail result in constant work. Lowering keeps the
retained outer tail statement on its task stack with a value-preserving flag: each label enters its usual jump
target before the converted tail is evaluated. C99 6.8.1p4 (printed p. 132,
PDF p. 144) and
[GCC Statement Exprs](https://gcc.gnu.org/onlinedocs/gcc/Statement-Exprs.html)
support ordinary labeled tails. Direct case/default tails would require an
outer switch to enter a statement expression, which GCC and Clang reject;
semantic regressions preserve that diagnostic while checking tail typing.
Execution tests therefore use legal internal case/default dispatch and jumps
from those arms to an ordinary labeled value tail.

Object-size modes, expect probabilities, assume-aligned alignments, and
prefetch read/write/locality operands have requirement-specific diagnostics
and goldens. Fixed-parameter checks retain round 5's converted-value rules;
prefetch ICEs retain their original width, and optional alignment offsets
remain allowed at runtime. Incompatible argument types emit only conversion
errors, without an additional value-constraint error. Both new goldens retain
following declarations and exact source spellings.

The focused `Pass::Inline` regression calls a small dynamic-alloca function
from a loop, asserts its call survives, and checks literal return values and
at most 512 retained interpreter byte cells for 1 and 10,000 iterations.
The original exclusion is retained: inlining would extend each allocation's
lifetime to the caller's return. See
[GCC Stack Allocation](https://gcc.gnu.org/onlinedocs/gcc/Stack-Allocation.html).

Round-6 validation passed on Windows: `cargo test --all-targets` (1,611
library tests passed, three existing ignores, and every integration target),
all 26 feature-enabled allocation tests, nightly formatting and format checking,
all-target Clippy with warnings denied in debug, release and feature-enabled
configurations, and `git diff --check`. The plain CLI was rebuilt last.
Removing the dynamic-alloca inliner exclusion made the new call-retention
assertion fail; restoring it passed both iteration counts. Both execution
fixtures returned zero with GCC and Clang at O0/O2. Linux native execution
was unavailable because WSL returned access denied. Shared LLVM junctions
were preserved, and nothing was staged or committed. The whole-file commit
plan is `target/commit-plan.md`; check logs are under `target/round6/`.


## Retained occurrence, parameter and runtime-size correspondence

`CorrespondenceFacts` retains source-ordered `DeclarationFacts` with typed
`OccurrenceId` and `EntityId`, accepted binding, initializer association,
prototype parameter facts and new declarator-bound actions. Named declarators
are copied values: their arena-owned suffix-list identity indexes the occurrence,
including parenthesized suffix aliases. No copied-value address or source-vector
comparison identifies an occurrence. Rejected declarations keep an occurrence
with no accepted binding/entity. The initializer association is retained now;
subobject placement plans belong to the initializer-plan migration.

`Parameter` retains its prototype binding and checked type-site actions during
parameter-list construction. `FunctionRecord::parameter_facts` keeps prototype
and body bindings, declared and incoming/promoted types, the original type before
array/function adjustment, and entry actions in parameter order. Unnamed and
invalid entries retain their ordinal with absent bindings. K&R declaration-list
actions retain their written order separately from identifier-list incoming
argument order. Bound expressions and the body use the same parameter storage
through the retained alias pairs. Inspection reads static minima by binding ID.
Correspondence construction and consumption visit parameters and occurrences;
there is no per-function translation-unit binding scan.

`TypeNameFacts` gives each written type name a deterministic `TypeNameId`,
resolved type and size-query record. Both producer lookup and retained queries
use syntax identity. `RuntimeBound` retains the typed integer expression, its
required size_t conversion, written evaluation site and saved-extent dependencies.
Distinct derivations keep distinct bound IDs, even when their expression spelling
or element type agrees.
Declaration, parameter, cast and type-operand sites retain the ordered actions
that execute; typedef uses reuse saved extents. Dependency reduction includes
size and stride uses in embedded statement expressions.

`SizeFacts` interns a shared `SizeFormula` DAG of byte constants and products
with constant extents or `BoundId`s. Finalization visits canonical types once,
after nominal tag layouts complete, sharing each child formula. Cached constant
sizes preserve fixed-size emission. Allocation, runtime `sizeof`, subscript,
pointer arithmetic and increment strides query this same graph. Lowering assigns
SSA extent variables and emits formula products; it does not rediscover bounds
or reconstruct products from types.

`SizeQueryFacts` records a formula and exactly which operand and written bound
or typeof actions execute. Constant queries suppress both operand and type-site
effects, including VM pointers with fixed pointer size. Runtime VLA queries
execute the retained actions and, for expression operands, the retained operand.
Missing required facts in a lowerable modeled node produce `MissingFact` with
provenance. The control graph still rejects entry into VM declaration regions;
VM typedef/pointer protection does not allocate stack storage.
C99 §6.7.5.2p5, p. 117 (PDF p. 129), §6.9.1p7,10, p. 142 (PDF p. 154),
§6.5.3.4p2, p. 80 (PDF p. 92), and §6.5.6p8, p. 83 (PDF p. 95).
Validation and corpus evidence: [M2 receipt](docs/research/semantic-facts-m2.md).

## Retained resolved expressions, calls, tails and members

**M3 is complete.** `ResolvedFacts` retains one `Designation` per expression
ordinal and sparse call, member and statement-expression records. Expression
completion copies one immediate selected child's leaf/binding and conversion
summary. Parentheses, `__extension__`, `_Generic` and `__builtin_choose_expr`
therefore cost O(1) per edge, without recursion or repeated chain walks.
Conversions on the outer node remain separate from conversions on its selected
children. Scratch conversion summaries track count, first kind and final type
while the existing contextual conversion records are produced.

`CallFacts` records `Callee::Direct` with entity and binding, `Indirect` with
the callee expression ordinal, or `Builtin` with its optional named binding,
designation-preserving directness and checked instance. It retains the point-of-use
function type, fixed prefix, prototype/ellipsis status and each argument's expression ordinal
and converted type. Argument ordinals reference the existing conversion runs;
later composite binding types never replace the written call's type. M4
retains checked scalar/library/varargs instances; M6 registered the remaining
families, whose calls retain no instance. Overloaded builtins may lack an
ordinary function type; ordinary lowerable calls require it.
M7 retains the entity's known definition; `unprototyped_external` combines it
with the binding's point-of-use type. Returns-twice and unsupported-builtin
capability refusals are unchanged.

GNU implicit function declarations still precede identifier typing. Discovery
forwards callee context through immediate parentheses/extension children on the
ordinary work stack; it does not walk a chain before every reduction. Compile-time
selections reuse completed designation facts. Function pointers, casts, address
and dereference operators, comma/conditional expressions, converted block values,
extra outer conversions and conversion-changing children stay indirect.

`StatementExpressionFacts` retains the block, outer labeled tail, optional value
expression, prefix length and converted result type. Statement continuations
forward one child's tail result; block reduction inspects only its last immediate
item. Empty/declaration/nested-compound endings yield void. Labels execute before
the converted tail value, and aggregate snapshots still precede lifetime cleanup.
The retained expression-effects record summarizes the block's statements.

Lowering's linear address-use scan and builtin dispatch read retained callee and
designation records. Call scheduling and completion share `CallFacts`; member
access reads `MemberFacts`; GNU block scheduling reads its retained tail/prefix.
The old chain-walking helpers, repeated direct-callee checks and owning-record
recovery are deleted. Constant-time selection/tail helpers are semantic-private.
Missing required facts report `MissingFact` with the written node's provenance,
including member references in static address initializers.
C99 §6.5.1p5, p. 69 (PDF p. 81), §6.5.2.2p6-7, pp. 71-72
(PDF pp. 83-84), §6.5.2.3p3-4, p. 73 (PDF p. 85), and §6.8.1p4,
p. 132 (PDF p. 144); C11/GNU selections and GNU statement expressions.
Validation and corpus evidence: [M3 receipt](docs/research/semantic-facts-m3.md).

## Retained builtin contracts and checked instances

**M4 is complete.** `src/builtins.rs` is a phase-neutral, static descriptor index.
The scalar and library shards own exact spellings, append-only `BuiltinId`s,
signatures expressed in target scalar/size/pointer patterns, closed type and
operation rules, operand conversion/evaluation/constant constraints, feature and
naming policy, effect classes and library equivalence. The generated sorted name
index maps one spelling to one ID; `scripts/generate_builtin_index.py` preserves
IDs when rows move or new entries are added, writes the file as rustfmt formats
it, and with `--check` (run in CI's formatting job) fails when the index has
drifted from the shards. Descriptors contain no syntax,
semantic types, IR opcodes, checker/lowerer callbacks or diagnostic messages.
Constraint identities adapt to the existing `SemanticErrorKind` catalog.

Lookup first respects a visible user binding. `BindingOrigin` then distinguishes
`User`, `Intrinsic(BuiltinId)`, `ImplicitOrdinary`, `ImplicitLibrary` (the
implicit declaration of a library builtin's ordinary name, which a later
declaration replaces) and unknown reserved `OpaqueIntrinsic` bindings.
Unknown reserved names keep opaque signatures. Plain implicit alloca is GNU-only;
ordinary implicit library names are hosted-only. Reserved library aliases keep
their signatures in freestanding mode. The stream output functions follow
each compiler's own table: `__builtin_fprintf` and the `v*printf` aliases
exist for both identities; `__builtin_fputs`, `__builtin_fputc`,
`__builtin_putc`, `__builtin_fwrite`, `__builtin_imaxabs` and the
`_unlocked` forms for GCC only (GCC 15's `__builtin_uabs` family is not
provided: the GCC identity claims GCC 14). GCC types a stream parameter `void *`
(`BT_FILEPTR`), so its aliases and its implicit declaration of `fprintf`
need no `<stdio.h>`; Clang forms `FILE *` from the latest `FILE`
declared in the translation unit's context, a typedef or a tag
(`Analyzer::declares_stdio_file`), rejects the alias without one
("requires inclusion of the header <stdio.h>") and then declares an undeclared `fprintf`, `vfprintf` or
`fwrite` as `int ()` like any other name. `fputs`, `fputc`, `putc`,
`imaxabs` and the `_unlocked` functions are library builtins of GCC alone
(`builtins::gcc_name`), the last only in a GNU mode. Under GCC's identity
a strict ISO mode has an ordinary name only from the revision that has the
function (`builtins::strict_revision`), so `imaxabs` and `vsnprintf` are a
`-std=c89` program's own names; Clang has every name in every mode. The
library type an undeclared call takes is the call's alone: a later
declaration of another type replaces the builtin instead of conflicting
with it (`Analyzer::implicit_builtin`). GCC's implicit declaration of a
builtin whose type is compatible with `int ()` has that type, so a call
passes its promoted arguments, of any number. `__builtin_abs`, `__builtin_labs`,
`__builtin_llabs` and `__builtin_imaxabs` fold a constant operand
(`Analyzer::fold_absolute_value`). Clang's `__builtin_` library aliases
must be called directly; GCC's have the library function's address. The fabs/fabsf/fabsl aliases share the
registry's double/float/long-double contracts; host implementations remain backend
capabilities.

Named scalar, library and varargs calls and keyword varargs/offsetof retain an
arena-owned `BuiltinCallFacts` in M3's `Callee::Builtin`. Keyword forms have no
named binding. Instances retain descriptor ID, checked operation, result and
operation types, result folds, effects and normalized operands. Each operand
retains its converted type/constants, bit-field precision and evaluation mode:
value, storage address, adjusted list pointer, effects only, unevaluated or type.
System V pointer parameters read an adjusted list pointer; Win64 cursors retain
storage-address uses. Lowering's address-use scan consumes the retained binding
uses. No synthetic `Builtin` AST is allocated for ordinary varargs calls in either
phase, and lowering does not decode scalar spellings or reconstruct operand shape.
IR emission and varargs ABI expansion keep their existing algorithms.

Fixed-parameter constants are checked after target conversion; probability rounds
to double before finite endpoint checks. Prefetch constraints retain original ICE
width, including 128-bit immediates. Assignment compatibility precedes dependent
constant diagnostics. Dedicated overflow, floating and varargs handlers keep their
type/precision/layout rules. Existing semantic/diagnostic/IR goldens are unchanged.

Exhaustive scalar/library agreement tests cover all current targets,
strict/GNU modes and hosted/freestanding environments. M5 later consumed the
registry's effect classes in the retained expression effects; M6 (below)
registered the remaining families; M7 retains the effective external-symbol
and returns-twice policy.

C99 §6.5.2.2p7, p. 72 (PDF p. 84), §6.2.1p4, pp. 29-30
(PDF pp. 41-42), §7.15.1, pp. 249-251 (PDF pp. 261-263),
and §7.1.4, pp. 166-167 (PDF pp. 178-179); scalar intrinsics are GNU
extensions. Validation and corpus evidence: [M4 receipt](docs/research/semantic-facts-m4.md).

### Builtin families in the registry

**M6 is complete.** Every builtin spelling and keyword form has exactly one
registry descriptor: the atomic shard (already registered with atomic
execution), the generated `src/builtins/x86.rs` shard, and the handwritten
`vector.rs` and `type_generic.rs` shards, beside the scalar, library, math and
checked shards. There is no other recognizer: `builtins/names.rs`, the
`LegacyIntrinsic` origin and the family name predicates are deleted.
`__has_builtin` reads the registry directly (keyword forms where the keyword
is active, ordinary calls by naming policy) and never consults semantic
analysis or a local binding.

Family descriptors name a closed `TypeRule` (`X86Signature`, `VectorShuffle`,
`VectorOverload(op)`, `ConvertVector`, `BitCast`, `TypesCompatible`,
`ChooseExpr`, `TypeClassify`, `Math128(rule)`, `Atomic`) and the dedicated
handler keeps its algorithm. `common_builtin_call` is the single named-call
entry: it reads the binding's descriptor once and dispatches on the rule;
`type_builtin` does the same for keyword forms through `registry::keyword_descriptor`,
the adapter from the one keyword classifier. Overload, binary128 and
classification handlers take their operation from the descriptor payload, not
from the spelling. The x86 signature is projected from symbolic
`Vector`/`VectorPointer` signature types; each immediate is an argument rule with
`ConstantConstraint::Immediate(low, high, mask)`, checked after prototype
conversion and reported through the `Immediate` diagnostic identity. Families
whose calls have no single C type use the `Opaque` signature, so their
undeclared bindings keep the unprototyped unknown-result type they had.

Family operations are `BuiltinOperation::Semantic(_)` (classification, type
compatibility, constant selection and binary128 primitives: checked and folded
or selected here) or `Unsupported(X86 | Vector)`. Neither retains a
`BuiltinCallFacts` instance (`BuiltinOperation::retains_instance`), so their
effect summary stays `UNKNOWN` and lowering keeps its earlier refusal (an
unsupported builtin, or the opaque binding's unanalyzed type); a keyword form's spelling that is an identifier because its keyword is
disabled stays an opaque reserved name. Two header calls of the x86 generator,
`__builtin_popcount` and `__builtin_popcountll`, are merged into the scalar
descriptor after a test checks that the signatures agree.

GCC's untyped calls ([Constructing
Calls](https://gcc.gnu.org/onlinedocs/gcc/Constructing-Calls.html), added
2026-12-10) are three scalar descriptors under `Feature::GccOnlyBuiltins`
with the fixed type rule, typed as GCC 14's `builtins.def` types them:
`void *__builtin_apply_args (...)`, whose arguments are evaluated and
ignored, `void *__builtin_apply (void (*) (), void *, size_t)` and `void
__builtin_return (void *)`. The callee's type is the
new `SignatureType::UntypedFunction`, a pointer to a function of
unspecified parameters returning `void`, which a pointer to any function
whose parameters undergo no default promotion is compatible with (C99
§6.7.5.3p15), so `__builtin_apply (foo, ...)` needs no cast for `void foo
(int)`. The operands convert as prototyped arguments: an `int` for either
pointer and a pointer for the byte count are GCC 14's `-Wint-conversion`
error (allowed by `-Wno-int-conversion`), and a pointer to a variadic
function its `-Wincompatible-pointer-types` error; a `void *` callee is
accepted, as GCC accepts it outside `-pedantic`. A call of
`__builtin_return` does not return to its caller (`emission/noreturn.rs`)
and is a return from the function (`reachability.rs`,
`Exits::live_apply`): a non-void function that ends with one has no
missing `return`, and a `noreturn` function that control reaches one in
gets GCC's "'noreturn' function does return" at the first such call,
which GCC's middle end prefers to the closing brace and to a `return`
statement (`sema-builtin-return-gcc.c`). Clang has none of the three: under its identities the names are
unknown builtins. Lowering and the back ends are in
[middle-end.md](middle-end.md#gccs-untyped-calls-__builtin_apply-2026-12-10).

Decimal floating types in signatures (2026-12-11): `SignatureType::Decimal(format)`
projects to the decimal type, so GCC's 24 decimal builtins
(`src/builtins/decimal.rs`) are ordinary prototyped descriptors: the
constructors take `BuiltinOperation::FloatConstant(type, SpecialValue)`
(infinity, quiet or signaling NaN) and the fixed-type classifications
`BuiltinOperation::Float(operation, Some(type))`, whose operand type is now a
signature type rather than a binary `Scalar`. A descriptor whose signature
names a decimal type exists only where the target has the types
(`BuiltinDescriptor::accepted`, as GCC defines no builtin whose type is
missing), which keeps `__has_builtin` and implicit declarations in step
with the types without a per-builtin feature. GCC's `__builtin_tgmath` is a
type-generic family descriptor (`TypeRule::Tgmath`,
`SemanticOperation::Tgmath`): `builtins/tgmath.rs` selects the function,
converts the trailing arguments to its parameters (or types a selected
builtin as a direct call of it, with its checks and folds), and records the
selection; `retain_call` then retains the call's facts as a call of that
function with those arguments (`CallFacts::selected`), so lowering emits an
ordinary direct or indirect call, or the selected builtin, and never sees
`__builtin_tgmath`. A `&` before a builtin among the functions names the
builtin, and each function is recorded as it is checked, so a builtin
there gets GCC's error about the function and not also the one for a
builtin named outside a call. `builtins/common.rs` folds `__builtin_expect`
from its value operand alone (`constant_tree` decides, per identity,
whether a constant value is one the claimed compiler folds there, and
`__builtin_fpclassify`'s class codes use the same rule); a folded call, or
under GCC's rules one whose value is another `__builtin_expect`, records
that its expected value is never evaluated, which the operand's retained
`ArgumentEvaluation::Unevaluated` carries to lowering. The forms where bcc
evaluates a hint the claimed compiler drops, like the selection rules, are
in [language-standards.md](language-standards.md#decimal-floating-types-2026-12-11).

`tests/fixtures/semantic/builtin-names.snap` pins every recognized spelling's
`__has_builtin` answer in four configurations and the binding origin, type and
diagnostics of an undeclared call; the snapshot keeps its own names under test.
The reserved builtin type names (`__builtin_va_list`, `__int128_t`) still have
no type descriptor. Validation: [M6 receipt](docs/research/semantic-facts-m6.md).

## 2026-10-13: Torture representation types and constant forms

GNU `packed`, `aligned` and scalar `mode` now retain concrete types and layouts.
Packed enums select the smallest compatible integer representation. Alignment
belongs to the completed declarator, including arrays and pointers; aligned
typedefs can weaken their alignment, while ordinary object declarations cannot.
Record and member packing retain the original member types for ABI classification
and lower the guaranteed alignment of member accesses and initializer stores.
`_Alignas` operands are analyzed before declaration completion, with C11
§6.7.5p2-6 constraints (printed p. 127; PDF p. 145). GNU forms continue to obey
the existing extension policy, including `Deny` in GNU dialects.

GNU union casts require an exactly compatible member type and produce a union
rvalue. A static initializer may be one when its operand is a constant the
member accepts: lowering writes the member over a zeroed union, and GCC's rules
refuse the operands GCC folds only as expressions (`language-standards.md`,
`UnionCasts`). GNU range designators require ordered nonnegative integer
constant endpoints within bounds, infer incomplete array bounds from the upper endpoint,
and retain once-only expression evaluation. Existing `typeof`, type compatibility
and `offsetof` queries consume these retained types without a separate feature
implementation. Floating sign, infinity and sign-copy builtins retain signatures,
operand constraints and constant results, preserving signed zero and NaN payloads.

Decisions: use explicit arena-backed work stacks and retained type-handle
alignment, existing scalar/memory IR, and the shared byte/relocation initializer
representation. Do not add stack introspection, nonlocal jumps, argument replay,
label relocation, inline assembly, vector or complex lowering here. The first
four require backend/interpreter control or ABI subsystems; aggregate varargs
and VLA lowering remain owned by the separate worktree. The dated corpus report
in `docs/research/gcc-torture-execute-results.md` contains the exact inventory,
counts, implementation references and validation evidence.

### PR #42 round-1 layout and alignment repairs (2026-10-13)

System V packed bit-fields honor explicit member alignment, including a
one-byte request that starts a new byte. Packed union bit-fields occupy only
the bytes their bits require. Microsoft allocation units remain unchanged;
bundled Clang gives the aligned packed example size/alignment 4/4 on MinGW
and 4/1 on MSVC, which ignores that member alignment. The Linux result is 8/4.
These choices follow the [GCC packed and aligned attribute sections](https://gcc.gnu.org/onlinedocs/gcc/Common-Attributes.html)
and C99 §6.7.2.1p10 (printed p. 102; PDF p. 114).

Packed fields may straddle their declared storage slot. Lowering accesses
exactly their occupied bytes and uses a sufficiently wide integer for their
values; a 128-bit field reaching a seventeenth byte is assembled in value
coordinates. Static initializers merge those bits without discarding neighboring
fields, as required by C99 §6.7.8p19 (printed p. 127; PDF p. 139).

Recognized `aligned` operands retain parsed expression syntax and use semantic
ICE evaluation for `sizeof`, alignment queries, enum constants, casts and
arithmetic (C99 §6.6p6, printed p. 95; PDF p. 107). Raw attribute tokens and
provenance remain available; expression syntax and frame pools use arenas.
`vector_size` keeps its existing token reducer. Multiple `_Alignas` specifiers
combine into the strictest request before comparison with the original natural
alignment. That comparison, and type operands, use size-independent array
alignment for VLAs and VLA typedefs (C11 §6.7.5p4,p6, printed p. 127;
PDF p. 145).

Regressions in `src/lowering/tests/layout.rs` cover layout queries, interpreter
execution on all four targets and native LLVM execution with and without its
optimization passes. Semantic tests cover weakened VLA alignment, constraint
diagnostics, following-declaration recovery and deeply nested alignment operands.
Each reported finding was reproduced by a failing regression before its repair.
Bundled Clang checked all four target triples. GCC 13.2 with
`-mno-ms-bitfields` checked System V record rules at O0/O2 on the Windows host;
Linux-native GCC execution was unavailable because WSL access was denied.

## Type-site execution and aggregate alignment

`Types::aggregate_value_layout` reads the completed nominal tag layout. Storage
alignment retained on a declaration or aligned typedef does not change the
aggregate argument's ABI layout, including variadic calls and `va_arg`.
`Member::explicit_alignment` retains alignment written on the member's own
attributes or `_Alignas`; inherited typedef alignment remains on its type.
GNU packed layout uses only explicit member alignment to override packing.
MSVC preserves Clang's inherited-alignment policy for ordinary packed members
and its existing rule ignoring explicit alignment on packed bit-fields.

`BoundSiteFacts` retains the base/resolved type and required `typeof` operand
evaluations on each declaration and type-name syntax identity. The semantic
`TypeofDone` continuation determines VM status from the canonical type graph,
without array decay. Nested type operands compose already-retained site facts.
Non-VM expression operands retain an empty evaluation list. Typedef uses have
no original operand action: their extents are remembered, as required by
C99 §6.7.5.2p5 (p. 117; PDF p. 129).

Written sites retain only newly introduced runtime-bound identities, excluding
inherited bounds from an evaluated typeof operand or typedef. Lowering executes
the operand effects once before those new-bound actions. This preserves GCC's specifier-before-bound
ordering even where Clang chooses the opposite order. `sizeof` type queries
retain their evaluation mode separately: a constant `sizeof` suppresses type
operand effects, including `typeof` of a pointer to VLA. Runtime VLA size queries
execute the retained operand list.
The new tables are arena-owned and keyed by syntax identity; provenance remains
for diagnostics. Existing runtime-bound identities and extent SSA storage are
unchanged. The retained occurrence, parameter and size records above complete
the bound-action and formula interface.

Address-taking uses `FunctionRecord::parameter_aliases` to share the memory
requirement between prototype and body bindings before parameter storage is
chosen (C99 §6.9.1p10, p. 142; PDF p. 154). Bound expressions and body
expressions then address the same parameter object.

## Shared expression effects and entry actions

**M5 is complete.** `facts/effects.rs` produces one four-byte `ExpressionEffects`
record per expression ordinal, in child-before-parent order, when
`retain_expression` runs. It holds two contexts: reading the value and only
designating it (address-only and effects-only uses). Each context carries an
`EffectSet` of `WRITE`, `CALL`, `VOLATILE`, `CONTROL`, `LIFETIME` and
`UNKNOWN`, and a recipe kind. An empty set means the evaluation may be omitted;
it is not an optimizer promise that arithmetic cannot trap or be poison. Each
summary combines the retained summaries of the node's immediate children once,
so production is O(1) per operand edge with no recursion or suffix walk.

- Assignments and increments write; a store to a volatile lvalue is also a
  volatile access. Ordinary and indirect calls are `CALL`.
- A volatile read is `VOLATILE` only in the value context; `&v`, `&*vp` and
  `&p->vm` designate without access. Member bases and address-of operands use
  the designation context.
- `_Generic` and `__builtin_choose_expr` forward their retained selection only.
- Checked builtins use the registry instance: the descriptor's
  `BuiltinEffectClass` (pure/query none, write, control, allocate as
  `LIFETIME`, library as `CALL`) plus the operands their evaluation modes
  evaluate. Unevaluated and type operands contribute nothing; effects-only
  operands contribute their value context. Temporary M6 bridges are `UNKNOWN`.
- Constant `sizeof`, and `typeof` outside a VM type site, contribute nothing. A
  VLA `sizeof` takes its retained size-query operand and new bound expressions;
  a cast takes its `expression_actions` typeof operands and new bounds.
- A GNU statement expression opens a body summary; each completed statement
  adds its own expressions, loops and jumps add `CONTROL`, and declarations and
  nested definitions add `UNKNOWN`. The block closes the summary.
- Compound literals and unmodeled forms are conservatively effectful.

ICE eligibility remains separate. The existing rule still clears constant
eligibility when a cast's evaluated type-site actions are effectful, and an
overflow predicate folds only when its third operand's value summary is empty.

The same postorder retains effects-only recipes once the node's ICE state is
final. `EffectRecipe::None` and `EvaluateValue` or `StatementBlock` of the node
itself live in the dense record. `Sequence` (the node's own type-site actions,
then child uses) and `Conditional` (a condition evaluated once as a branch and
optional arm uses) live in a sparse map keyed by ordinal and context. A use
names a child ordinal and context. Short circuits and conditionals keep a
branch only when an arm's summary is non-empty; omitted conditionals branch on
their saved condition. ICE nodes execute nothing; volatile reads evaluate.
`SemanticTranslationUnit::effect_summary`/`effect_recipe` are the queries. A
child without a record makes the recipe unavailable, and lowering reports that
missing fact. The old per-node boolean purity pair and the lowering's
operator/volatility classification are deleted.
C99 §5.1.2.3p2, p. 13 (PDF p. 25), §6.7.3p6, p. 109 (PDF p. 121),
§6.5.3.4p2, p. 80 (PDF p. 92), §6.5.13p4-§6.5.15p4, pp. 89-90 (PDF pp. 101-102);
[GCC Statement Exprs](https://gcc.gnu.org/onlinedocs/gcc/Statement-Exprs.html).
Validation and corpus evidence: [M5 receipt](docs/research/semantic-facts-m5.md).

`FunctionRecord::parameter_facts` keeps each prototype-style entry action with
its original type and binding correspondence; `parameter_sites` keeps K&R
shared declaration actions in written order. Lowering initializes incoming parameters and
aliases first, then runs each site's typeof operand evaluations and newly introduced
bounds before the body. Prototype-only declarations do not execute entry actions.
C99 §6.9.1p10, p. 142 (PDF p. 154), §6.5.3.4p2, p. 80 (PDF p. 92);
[GCC Typeof](https://gcc.gnu.org/onlinedocs/gcc/Typeof.html) and
[GCC Integer Overflow Builtins](https://gcc.gnu.org/onlinedocs/gcc/Integer-Overflow-Builtins.html).

## GNU entity attributes and cleanup regions (2026-10-14)

This is the attribute part of semantic-facts migration M7: semantic analysis
validates attributes once and lowering consumes retained facts. The attribute
pass lives in `attributes.rs` and `attributes/`:

- **Name pass.** `check_attribute_list` visits each attribute specifier once
  (keyed by its arena identity) from every position the work stack reaches:
  declaration specifiers, declarators and pointer levels (abstract ones
  included), record, enum, member and enumerator attributes, and attributed
  statements. `catalog.rs` gives each name a rule; unknown names and dropped
  meanings warn, conventions are checked against the target, and meanings
  code generation cannot honor become `SymbolFacts::refusals`, which lowering
  reports as unsupported constructs at their provenance. Lowering's former
  calling-convention token parsing is deleted.
- **Entity pass.** After a declaration binds (and for a function definition
  when its binding is installed), `declaration_attributes` applies the entity
  attributes of its specifier chain, declarator, pointer levels and grouped
  declarators to a `Subject` (function, object, typedef, parameter or member)
  with Clang's applicability diagnostics. Weak, section, used, visibility and
  function alignment merge into `EntityAttributes` keyed by `EntityId`; the
  correspondence retains the linked-name entity map so lowering can find a
  binding's entity (`SemanticTranslationUnit::entity_attributes`).
  An x86 `target` attribute is read over the command line's features into
  `EntityAttributes::target` (`attributes/function_target.rs`), merged over
  the declarations as the selected compiler merges them: Clang's first per
  declaration, inherited, another text refused as multiversioning; GCC's
  every one per declaration, the latest declaration's replacing.
- **Completion.** `finish_attributes` runs after translation-unit definitions
  are final: alias requests resolve through chains to a definition by C name
  (`SymbolFacts::aliases`), with target, kind, cycle and type checks; alias
  declarations never become tentative definitions. Function definitions with
  constructor or destructor requests are registered in definition order
  (`SymbolFacts::init_functions`); parameters are refused.
- **Cleanup regions.** `cleanup(f)` is validated at the declaration and opened
  by a `DeclarationEnd` continuation after the declarator's initializer, as a
  `RegionKind::CleanupDeclaration` region with `CleanupKind::Call { variable,
  function }`. It joins the M1 region tree additively: `nearest_cleanup` now
  links both VLA and call cleanups, so every retained transition (normal
  exits, jumps, returns, switch dispatch) lists the calls to make, innermost
  first; `nearest_cleanup_declaration` and `Ancestry::first_entered_cleanup`
  (the VM query, generalized over the link) find entered cleanup scopes in
  O(log R). `attributes/jumps.rs` reports gotos and switch cases entering a
  cleanup scope; the computed-goto check below reports indirect gotos that
  could enter or leave one. Lowering marks cleanup variables address-taken and emits the
  calls from the same transitions that release VLA storage.

On ELF targets, named BSS sections are checked before lowering, independently
of the selected backend. `target/sections.rs` classifies BSS and TLS linkonce
families for both semantic analysis and native emission. Externally emitted
and explicitly used function definitions receive `BssFunction`; omitted static
and inline-only bodies remain valid. After entity completion supplies inherited sections,
`initializers/bss.rs` walks retained initializer operations backwards and
reports each emitted object's first surviving nonzero or relocated leaf at its
initializer. Semantic checks and lowering share entity reachability: evaluated
references from emitted functions and object initializers retain internal
objects, while references owned only by omitted functions do not. Unused
function-local static and thread-local objects are retained with every emitted
function when `CompilerConfiguration::optimization().0` is false, exactly when
`__OPTIMIZE__` is undefined (the default, `-O0`, native B0 and `--opt=none`
without another enabled optimizer). This models Clang O0 within the emission
evaluator's supported forms; static duration is
C99 §6.2.4p3, p. 32; PDF p. 44. Locals of omitted static or C99 inline-only
bodies remain omitted (§6.7.4p6, pp. 112-113; PDF pp. 124-125), including
`used` locals. With optimization enabled, only referenced or `used` locals of
emitted bodies are retained. Constant-untaken arms omitted as a whole by
Clang's code generation retain no local objects, even `used` ones. The shared
walk distinguishes a missing insertion point (`dead`) from omission of a whole
statement or operand (`elided`). Clang `EmitSimpleStmt` still visits declarations,
compounds, attributed statements and labels (including case/default) after a
jump or noreturn call. A non-simple statement without a label is skipped there,
including its nested declarations; labels inside GNU statement expressions count.
Folded switches elide unselected statements, unselected case labels included,
and keep only the blocks and labels leading to the selected label; the selected
label resumes emission before its facts are captured. Unevaluated sizeof/typeof/alignof operands, generic control
and unselected associations, unselected choose-expression arms and folded-away
label-free conditional/logical operands retain no local definitions. Runtime VLA operands
remain evaluated. Declaration contexts are finalized after typing, together
with reference contexts. Lowering consumes the same operand and statement
elision facts (C99 §6.8.4.1p2, pp. 133-134; PDF pp. 145-146).
Function-to-local edges and each initializer's outgoing references share the
same worklist, so a newly retained local retains its internal referents
transitively. Only unlowered references retain neither a function nor its
locals. Dead automatic initializers without labels and dead cleanup
registrations are omitted by sema and lowering together. Retained local storage
is defined independently of the executable expression walk, including statics
inside skipped operands. Lowering checks omitted internal referents before
creating a declaration. This decision feeds BSS validation, LLVM, both native object paths and
the interpreter. When optimizing, a reached inline-only function also retains
its `used` locals, matching Clang's optional-body section diagnostics even on
native and interpreter pipelines. Semantic checks still precede optimization:
a constant-read local such as `return b[0]` can be rejected where Clang O1/O2
folds the read and removes the object. This known difference does not attempt
to model LLVM's optimizer. Optimized optional copies of C99 inline-only bodies
retain their existing lowering policy.
A fixed-depth interval radix tree records later writes; scalar GNU ranges remain periodic queries and one coverage interval, independent of their
extent. Assignment conversion, negative floating zero, overwritten initializers,
union selections and bit-fields affect the final contents. Complex ranges use
sparse replay with a work budget linear in the written plan; budget exhaustion
conservatively defers to backend final-content validation. Nonzero aggregate,
string and bit-field GNU ranges commonly exhaust this budget from roughly
32–128 elements onward; nested ranges and partly overwritten pointer ranges
can do so too. These refusals lose the early source label, but cannot emit
invalid BSS data. Unmodeled initializers retain their existing capability
refusals; native emission also checks raw IR, and LLVM error diagnostics prevent
output from being written.

The constructor/destructor priority operand is parsed as an expression, as
`aligned`'s is, so the ordinary constant evaluator checks it. GNU extension:
GCC manual, "Common Function Attributes" and "Common Variable Attributes";
Clang Attributes Reference. C99 §6.2.2p2, p. 30 (PDF p. 42); §6.2.4p5, p. 32
(PDF p. 44); §6.8.6.1p1, p. 137 (PDF p. 149).

**M7 entity and symbol completion.** `facts/entities.rs` finalizes entities
after definitions, DLL/inline attributes and overload ABI names. The retained
record is sparse over functions and linked/static-duration objects; automatic
objects and parameters have no record. It joins binding and occurrence IDs, final type, definition and
initializer association and known function definition. Per-occurrence
`FunctionPolicy` keeps body permission and end policy so a GNU inline body and
its replacement definition can differ. Each binding keeps its point-of-use
type; open-call policy queries that type and the entity's known definition.
Lowering decides reachability and generated symbol names, and keys private inline bodies by semantic identity even when another
entity's asm request names the same external symbol.

Function values of GNU extern-inline fortify wrappers retain the external
symbol; direct calls can still use the private inline body. For Clang-style
`pass_object_size` overloads, value resolution selects the sole addressable
declaration before an explicit function-pointer cast changes its type (C99
§6.3.2.3p8, p. 48; PDF p. 60). Static relocations consume that same retained
selection as runtime identifiers, including glibc `getcwd`/`read` wrappers and
SQLite's generic syscall-pointer table (issue #81).

Assembler labels retain decoded names and provenance, inherited by entity
identity. Invalid requests retain capability refusals with the same lowering
stage, text and function-emission filtering. Colliding IR definitions and
aliases involving asm labels remain downstream refusals. `FunctionEnd` preserves
the C-identifier-only `main` zero-result rule, including asm-renamed and private
bodies; hosted and language-mode refinements are separate behavior changes.
Convention occurrences retain the resolved target convention or unsupported
request, source and owning function, including abstract callable type sites.
Existing convention diagnostics and default C type identity are unchanged.

The entity's effective returns-twice fact combines existing
`EntityAttributes::returns_twice` with assembler requests through
`builtins/external.rs`. That neutral catalog also exposes library signatures
from the registry for independent host/textual-IR validation. `Types` provides
whole-object readonly storage, retained VM classification and natural layout
queries; `TypeId::is_volatile` is the canonical volatile-access predicate.
Initializer placement and symbolic constant decomposition remain M8/M9 work.
Validation and measurements: [M7 receipt](docs/research/semantic-facts-m7.md).

#### Labels as values (2026-10-14)

GNU `&&label` ([GCC Labels as Values](https://gcc.gnu.org/onlinedocs/gcc/Labels-as-Values.html))
types as a `void *` rvalue address constant (`ConstantClass::Address`) and
resolves through the ordinary label lookup, so GNU local labels keep their
lexical identity. Outside a function it is `LabelAddressOutsideFunction`.
The first `&&` of a label numbers it among its function's address-taken labels:
`ControlFacts::address_taken(function)` lists them in that order,
`LabelFacts::address` holds each position, and `ControlFacts::label_address`
maps every `&&label` expression to its `LabelId`. Lowering uses the position as
the IR label number, so static initializers lowered before the body agree.
`LabelFacts::evaluated` says whether some `&&label` naming the label is
evaluated (2026-12-10): each use records its `sizeof` and reference contexts,
resolved at the end of the unit as references are, so `sizeof(&&a)` takes no
address and lowering treats the function as it would without it.
A GNU nested function names a label of a function around it that
`__label__` declares (2026-12-10): the label is numbered among the
address-taken labels of the function it belongs to, not of the nested
function that writes `&&`, so that function's computed gotos are checked
against it and reach it. Without `__label__` the name is a label of the
nested function, and one never defined there is `UndefinedLabel`, GCC's
"label used but not defined".

`goto *e` records a jump to `ControlTarget::IndirectGoto(function)` with an
empty transition (like Clang, it releases no VLA storage it leaves) and
converts `e` to `const void *` under simple-assignment constraints
(`InvalidComputedGoto` otherwise; C99 §6.5.16.1p1, p. 92; PDF p. 104). After
the unit is walked, each computed goto is checked against its function's
address-taken labels as Clang's jump checker does: none at all is
`IndirectGotoWithoutLabels`; a target inside a statement expression or the
scope of a variably modified identifier that the goto is outside of is
`IndirectJumpIntoStatementExpression` or `IndirectJumpIntoVariableScope`
(C99 §6.8.6.1p1, p. 137; PDF p. 149), reported once per goto at its first
such target with the region's start as secondary label. As in Clang, whose
jump checker treats a GNU cleanup scope as one an indirect jump may neither
enter nor leave, a target inside a cleanup variable's scope that the goto is
outside of, or any address-taken label outside the innermost cleanup scope
around the goto, is `IndirectJumpCleanupScope`. Each function's labels inside
a protecting region, and the first and last of its labels in region
preorder, are collected once, so the work is O(gotos + labels) plus one check
per goto and protected label; plain dispatch tables need no pairwise check
at all.

`&&a - &&b` for two labels of one function, in that function or in a nested
function that sees both, is `ConstantClass::LabelDifference`:
a constant with no folded value whose two labels `ControlFacts::label_difference`
retains. It survives parentheses and conversions to an integer of 32 to 64
bits no wider than the converted value, which static initializers accept
unless the destination is a bit-field, matching Clang; `_Bool`, narrower and
128-bit types, a narrowed difference widened again and arithmetic on it are not
constants. GNU `void *` arithmetic
([GCC Pointer Arith](https://gcc.gnu.org/onlinedocs/gcc/Pointer-Arith.html),
`Feature::VoidPointerArithmetic`) uses element size 1 for `+`, `-`, increments,
compound assignment and subscripts, and in address constants and constant
differences; a `void` subscript is an rvalue that is never read, and `sizeof`
of `void` is 1 in every mode.


## C99 real math builtin contracts (issue #47)

The neutral registry now covers the 57 C99 real math families in float, double
and long-double precision, including output-pointer functions, target-width
integer results and `nexttoward`'s long-double second argument. Existing `fabs`,
`floor`, classification and sign-copy operations retain their implementations;
the new aliases lower to C libm symbols. Hosted Linux executables link libm
through both LLVM and native back ends.

`__builtin_inf*`, `__builtin_huge_val*` and literal-tag `__builtin_nan*` produce
arithmetic constants of their declared precision. Numeric NaN tags retain their
payload bits; dynamic tags retain normal call conversions and evaluate once.
The typed `isnanf`/`isnanl` aliases use the existing classification operation.
Clang's left/right rotate builtins for 8, 16, 32 and 64 bits retain unsigned
contracts and reduce counts modulo the width for constant and runtime operands.

All f/d/l signatures are semantic contracts on all four targets. The interpreter
executes binary32/64 and MSVC's binary64 long double; its existing binary80
execution refusal remains. LLVM executes GNU binary80 math through libm, while
the native x86-64 backend retains its binary32/64 support boundary.
C99 §7.12p3-5, pp. 212-213 (PDF pp. 224-225), §7.12.4-§7.12.13,
pp. 218-239 (PDF pp. 230-251), §7.12.11.2p2, p. 237 (PDF p. 249);
GCC Library Builtins and Clang Language Extensions (rotate builtins).

## Diagnostic parity follow-up (#49 and #54)

`TypeKind::Nullptr` retains the C23 null pointer type independently of ordinary
pointers. Its layout and lowering representation match pointers; constraints
admit pointer and Boolean conversions and reject integer/arithmetic misuse.
Nullptr literals have a constant null address and no effects. GNU function
pointer arithmetic uses byte stride, including subtraction.

The assignment conversion classifier accepts a separate diagnostic site while
retaining the conversion at the operand. Root declaration initializers use the
identifier, assignments use the operator, and diagnostics from expanded syntax
report at the invocation; tokens written as macro arguments keep their own
locations. Parser diagnostic folding still uses spelling provenance. New
null/pointer warning groups retain ordinary
conversion facts. K&R calls check the parameter types retained by a visible
definition without replacing the default argument promotions. `nonnull`
attributes retain pointer parameter positions in entity facts and merge them
over redeclarations; later direct calls check constant null arguments.

Predefined signature typedef sugar is looked up at the function declaration's
scope rather than the first use's active body scope. C89 `__func__` follows
Clang's reserved-identifier behavior without a C99 extension diagnostic.

## Binary128 arithmetic and folding (2026-10-27)

`crate::binary128` computes IEEE binary128 in software: addition,
subtraction, multiplication, division, `fmodf128`, square root and
comparison, conversions to and from every integer width, binary32, binary64
and the x87 format, and the exact `<math.h>` operations (rounding to
integers, scaling, decomposition). Each operation unpacks its operands,
computes the exact result with integers (or with a sticky bit for an inexact
quotient or root) and rounds once to nearest even at 113 bits, denormalizing
first below the smallest normal. NaNs follow libgcc's soft-float routines on
x86-64 (`config/i386/sfp-machine.h`): of two NaNs the one with the larger
fraction wins, a tie going to the first operand of `+` and `*` and to the
second of `-` and `/`; the result keeps its sign and is quieted, an invalid
operation gives the negative default NaN, and conversions keep the top of a
payload. `__extendxftf2` ignores the x87 integer bit, so unnormals and
pseudo-denormals convert as their fields say. A differential run of 200,000
random operand pairs (subnormals, NaNs, infinities and values near one)
through every operation and conversion matched libgcc and glibc
(`sqrtf128`, `fmodf128`) bit for bit; unit tests keep fixed vectors.

Semantic analysis folds binary128 constants with it. `ExpressionInfo` keeps
a folded floating value in one byte-aligned slot that holds either a
standard value in the host carrier or a binary128 one (real and imaginary
components, 32 bytes), read through `floating()` and `binary128()`; a
constant has one floating type, so the record stays 160 bytes. Whenever a
record is retained (`constrain_constant`) its value is made to belong to its
type: a floating constant keeps no integer value, and only a binary128 one
keeps a binary128 value. An operator whose operand was converted, such as a
conditional with an integer arm and a binary128 or `double` one, therefore
cannot fold later operators with the unconverted integer; `(1 ? N + 1 :
0.0q) == (1 ? N : 0.0q)` for `N` = 2^113 is 1, as in GCC and Clang. Folding:

- a `q`/`Q`/`f128` literal is its parsed value, an imaginary literal its
  imaginary part;
- unary `+` and `-`, binary `+ - * /`, comparisons (an integer result, false
  for an unordered pair except `!=`), conditionals, the comma operator,
  `__real__`/`__imag__`, `__builtin_complex` and the
  `__builtin_{inf,huge_val,nan,nans,fabs,copysign}f128` builtins fold; a
  mixed real and complex operation computes only the components the real
  operand takes part in (C99 Annex G.5.1);
- `convert_binary128` converts any arithmetic constant to binary128 exactly
  (integers round to nearest) and a binary128 value to a standard floating
  type with one rounding, as `__trunctfdf2` rounds, never through the x87
  carrier; to an integer type it truncates, and `(int)1.5q` is an integer
  constant expression like any cast of a floating constant (§6.6p6);
- static initializers convert a floating constant to an integer object of
  the destination's width and signedness, so `unsigned __int128` takes
  values from 2^127 up;
- `__builtin_nanf128` and `__builtin_nansf128` keep the low 111 bits of a
  tag wider than 64 bits, as GCC and Clang do; glibc's run-time `nanf128`
  saturates its payload at 64 bits instead;
- the product and quotient of two complex values, which `__multc3` and
  `__divtc3` compute with their own infinity recovery, are not folded:
  `unfolded_binary128` now marks only those and what is computed from them,
  and keeps them out of integer constant expressions.

Lowering emits a folded binary128 value as `fconst.f128` (or converts it to
the destination format for a static initializer), and static initializers
read it through `float_parsing::bits::binary128_bits`. A folded invalid
operation gives the NaN of its [`NanSource`](#folded-nans-2026-11-20): the
positive one GCC and Clang fold in a static initializer, or, in a function,
the negative default NaN libgcc gives at run time.

## Decimal floating arithmetic and folding (2026-12-11)

`crate::decimal_float` computes the decimal floating types in software, bit
for bit as libgcc's BID routines compute them on x86-64 in the default
rounding mode: addition, subtraction, multiplication, division and
comparison of each format, conversions between the three formats, to and
from 32- and 64-bit integers, and to and from binary16, binary32, binary64,
the x87 format and binary128. A value is a sign, an integer coefficient of
at most 7, 16 or 34 digits and an exponent; each operation computes the
exact result with the operation's preferred exponent (the lesser operand
exponent for a sum, their sum for a product, their difference for a
quotient) and rounds once to nearest even, so `1.0 + 2.00` is `3.00` and
`1.0 / 4` is `0.25`. Exact intermediates are fixed-capacity naturals on the
stack (`natural.rs`); nothing allocates.

libgcc's own choices are kept where IEEE 754 leaves them open or where it
departs from it: of two NaN operands the first propagates, quieted, with
its sign and canonical payload, and an invalid operation gives the positive
default NaN; `_Decimal32` arithmetic is computed in `_Decimal64` and
rounded back (`_addsub_sd.c`); a `_Decimal64` NaN converted to `_Decimal32`
keeps the low 32 bits of its payload divided by 10^9; a NaN converted to or
from a binary format keeps its payload's bits aligned to the top of the
other payload field, and a non-canonical payload reads as zero; the
signed integer conversions give the integer indefinite for a NaN, an
infinity or a value out of range and the unsigned ones 0; `__bid_floatsisd`
and `__bid_floatsidd` mistake `INT_MIN` (as `-NaN` and as the encoding
`0xffffffff80000000`), which only the run-time routines reproduce; and the
comparison routines return `long` values the caller tests against zero
(`le` gives -1 or 1, `ge` 1 or -1).

`src/decimal_float/libgcc_harness.c` prints libgcc's results for every pair
of 26 edge values per format (zeros of several exponents, cohort members,
ties, the extreme finite values, subnormals, infinities, quiet and
signaling NaNs with payloads, a non-canonical coefficient) and for random
operands; `every_routine_matches_libgcc_bit_for_bit` compiles it with the
host GCC and compares the directed cases and a sweep, and fixed vectors pin
GCC's constant encodings and a sample of libgcc's results where GCC is
absent. Against GCC 13.3's libgcc, the 10,738 directed cases and a
1,605,000-case random sweep match bit for bit.

Semantic analysis keeps a folded decimal value in the same byte-aligned
slot as a binary128 one (`FoldedFloating::Decimal`, read through
`ExpressionInfo::decimal`), so the record keeps its size; only a constant of
decimal type keeps one (`constrain_constant`). Folding (`decimal.rs`):

- a `df`/`dd`/`dl` literal is its parsed value;
- unary `+` and `-` (a sign flip, NaNs included), binary `+ - * /`,
  comparisons (false for an unordered pair except `!=`), `!`, `&&`, `||`,
  conditionals and casts fold;
- a conversion folds from any arithmetic constant: an integer rounds once,
  a binary floating value converts as GCC folds it, through its scientific
  spelling with at most 48 significant digits (`Cohort::Compiler`), and a
  decimal value converts to a binary type with one rounding, to an integer
  type by truncation (an out-of-range value does not fold), and to
  `_Bool` by comparison with zero;
- `(int)2.5dd` is an integer constant expression (C23 §6.6 paragraph 8,
  p. 95; PDF p. 108: a floating constant cast to an integer type), and
  static initializers store the folded value converted to the object's
  type;
- the decimal constructors fold to their special values, and the
  classifications and `fabs` of a constant fold
  (`fold_decimal_classification`): normal is finite, nonzero and at least
  `10^emin`, which for a coefficient of `d` digits and exponent `q` is
  `d + q > p - 1 - bias` (`Decimal::is_normal`).

## Folded NaNs (2026-11-20)

An invalid operation (`0/0`, `∞ - ∞`, `0 × ∞`, `∞/∞`) gives a NaN whose
sign IEC 60559 leaves unspecified, and the two computers that may produce it
differ: x86-64 at run time gives its default NaN, sign bit set
(`0xFFF8000000000000`), while GCC's `real.c` and LLVM's `APFloat` give the
positive quiet NaN (`0x7FF8000000000000`). The software floating library
(`float_parsing/soft.rs`) computes as the hardware does, so `constants.rs`
decides the sign afterwards, from `Analyzer::nan_source`:

- `NanSource::Compiler` outside a function and in the initializer of an
  object with static or thread storage duration, at file or block scope. Such
  an initializer is a constant expression computed at translation time
  (C99 §6.7.8p4, §F.7.5p1), and GCC 14 and Clang 23 fold it under every
  floating-point option (`-ftrapping-math`, `-fno-trapping-math`,
  `-ffast-math`, `-fcx-limited-range`) and pragma (`STDC FENV_ACCESS`,
  `clang fp exceptions`, `float_control`, `GCC optimize`), complex products
  and quotients included. A NaN that an invalid operation makes from
  operands that are not NaNs is then positive. The same holds in every scope
  wherever a context requires a constant (C99 §6.6p2): an array bound, an
  enumerator, case label, array designator, static assertion, bit-field or
  `_BitInt` width, alignment, attribute argument or `__builtin_choose_expr`
  condition (`Analyzer::constant_contexts` and `translation_nans`). GCC 14
  and Clang 23 fold `__builtin_signbit(0.0 / 0.0)` positive there in a block
  as at file scope, so one such expression has one value everywhere: an
  enumerator, an array type in a `_Generic` operand or an `_Alignas`
  operand. A bound that turns out variable length folds its constant
  operands the same way, as Clang does, and a parameter's bound too, though
  it is evaluated on entry to the function (§6.9.1p10). GCC folds `__builtin_signbit(0.0 /
  0.0)` there as well, but computes `0.0 / 0.0 + v` at run time, negative.
  In a function, an operand of an assignment, increment, decrement,
  compound literal or statement expression, and an argument of a call whose
  callee is not a builtin by its binding, keeps the hardware's NaN even in
  such a context (`Analyzer::runs_at_run_time`, `runtime_floor`):
  `char a[(out = 0.0 / 0.0, n)]` stores the negative NaN, as GCC and Clang
  do under trapping math. A context nested deeper inside that operand
  requires a constant again, like a static assertion in a statement
  expression.
  A complex sum or difference decides each part from that part of its
  operands alone.
- `NanSource::Runtime` everywhere else in a function body, automatic
  initializers included: every invalid operation keeps the hardware's NaN,
  exactly as before folded NaNs, and its IR is the same as before.

The tcc and msvc identities take `Runtime` everywhere, static initializers
included. TCC 0.9.27 folds only finite results (its `gen_opif`), so its code
computes every invalid operation at run time, and it rejects one in a static
initializer ("division by zero in constant"). There is no `cl` to compare
the msvc identity with.

A NaN operand passes through with its sign, as GCC's `const_binop` and
LLVM's `APFloat` pass it, and a negation flips it. Of two NaN operands, a
translation-time fold keeps the first at every precision, as both compilers
do, where x87 keeps the one with the greater significand. Binary128 folding
follows the same rule. A deferred call predicate (`enable_if`, `diagnose_if`) keeps
the hardware's NaN.

### Known limit: NaNs in a function

C99 §F.7.4p1 evaluates any other floating constant expression as if during
execution, and the compilers differ there. GCC leaves an invalid operation
for run time while math may trap, its default, and folds it under
`-fno-trapping-math`, except a product or quotient of two complex values,
which calls `__muldc3` or `__divdc3`. Clang folds it unless exceptions are
strict (`-ftrapping-math`, `STDC FENV_ACCESS ON` and the other pragmas),
except for an automatic aggregate whose whole initializer its evaluator
folds. Either may also propagate a folded constant through inlining. So
GCC's and Clang's code holds the positive NaN in some function bodies where
bcc's holds the negative one, and `printf` shows `nan` where bcc's program
shows `-nan`. A compile-time query of such an expression sees the
hardware's NaN too: in a function, `__builtin_constant_p(__builtin_signbit(0.0
/ 0.0) ? *p : 7)` is 0 under bcc and 1 under both compilers. A C23
`constexpr` object in a function is not yet folded as a constant either:
`constexpr double x = 0.0 / 0.0;` there is negative, where GCC makes it
positive.

PR #426 first tried to follow each compiler there, and then to fold only
values it judged final (returned, passed, stored). Six review rounds found
that any folded NaN that later meets a NaN computed at run time takes the
wrong operand's sign: x86 returns the first operand's NaN, and GCC, Clang
and bcc order operands differently (GCC keeps a constant second at `-O2`,
both commute some expressions at `-O0`, and LLVM folds `x + NaN` to the
constant). The value reached such operations through returns, later-defined
callees, function pointers, globals, `__builtin_assume_aligned`, `memcpy`
and returned structures, so no local analysis was sound. Main's NaN matches
every combination of two run-time NaNs, so bcc keeps it in every function.

### Known limit: a static NaN meeting a run-time NaN

When a positive NaN stored in a static object meets a negative one computed
at run time, x86 returns the NaN of the instruction's first (destination)
operand, so the result's sign depends on the operand order of the generated
code. bcc puts the left operand first, as Clang does at `-O0`; GCC often
computes the run-time operand into the destination whatever the source
order. For `static const double k = 0.0 / 0.0;` and a run-time `v / v`,
`k + v / v` is `-nan` under GCC 14 and `nan` under Clang 23 and bcc. Before
folded NaNs every NaN was negative, so the order never showed. Matching GCC
here would mean following its register allocation, not a rule.

Remaining differences in static initializers, each the same before and
after folded NaNs:

- `compiler_nan` looks only at the operands of the whole complex operation,
  while GCC and `APFloat` make each NaN made inside a complex operand
  positive (`(∞ + ∞i) * 0`, `(0 + 0i) * (∞ + NaN i)`).
- `(_Complex T)-NAN` gets the imaginary part `-0`; both compilers give
  `+0`.
- GCC canonicalizes the payload of a NaN operand in a complex product it
  folds through MPC (`-nan(0x123) * 0`).
- TCC 0.9.27 rejects a static initializer that makes a NaN from an invalid
  operation, which bcc's TCC identity accepts, with the hardware's NaN.

## Half-precision folding (2026-10-27)

`Scalar::Float16` is `_Float16`, IEEE binary16 (2 bytes, alignment 2), a
distinct type ranked below `float`, so `h + 1` is a `_Float16` and `h + f`
a `float`; default argument promotions leave it alone, as GCC and Clang do.
`Scalar::ComplexFloat16` is `_Complex _Float16` (4 bytes, alignment 2), and
`Scalar::BFloat16` is `__bf16`, bfloat16 (2 bytes, alignment 2), which
ranks below `_Float16`, so `b + h` is a `_Float16`. `crate::half_precision`
converts every format to binary16 rounding once, and an `f16` constant reads
its spelling rounded to odd at binary128's precision, so both its binary16
value and its value rounded once to `float` are exact (`HalfConstant`).

Neither compiler computes in binary16 on x86-64, and they keep the excess
`float` precision in different places, so folding follows the identity
(`Analyzer::half_in_float`, `CompilerConfiguration::half_in_float`):

- GCC (`-fexcess-precision=standard`, its only behaviour for `_Float16`):
  every `_Float16` value is folded at `float` precision, constants
  included, and only a conversion to `_Float16` rounds it. An integer
  operand converts to `float`; `?:` and the comma operator keep the
  excess; a conversion to `float`, `double` or an integer converts the
  excess value.
- Clang: a `_Float16` operation's folded value is its constant evaluator's,
  rounded to binary16 after each operation, which `static_assert`, enum
  constants and static initializers read; `(int)(60000.0f16 * 2 / 4)` is
  `INT_MAX` there. Its function code keeps a chain of `+`, `-`, `*`, `/`
  and unary `+`/`-` in `float` and rounds at the chain's root, so such an
  operator is a `runtime_query` and lowering evaluates it. Every other use
  reads the rounded value (`floating_value`).

`half_operand` gives the value an operand contributes to an operator, and
`half_result` the operator's folded value. Lowering's `half.rs` applies the
same rules to the values it computes.

`__bf16` and `_Complex _Float16` follow both rules too (`half_format`;
verified against GCC 15 and the pinned Clang). With Clang a `__bf16` operand
of a `_Float16` operation reads its value rounded to bfloat16 and then to
binary16, and GCC its excess; the complex type's folded parts round
together. GCC's `bf16`/`BF16` constants (`FloatTokenType::BFloat16`) are
read like `f16` ones and have GCC's "non-standard suffix" extension
diagnostic; Clang has no such suffix. `_Complex __bf16` is refused for both
identities (`ComplexBFloat16`), as both compilers refuse it.

An integer constant converts to a floating type with one rounding from its
exact value (`converted_floating`), not through the 64-bit x87 carrier
`floating_value` holds it in, so a 128-bit integer whose last bit decides
a tie folds as GCC and Clang fold it; binary128 constants convert to the
16-bit types with one rounding too.

`Scalar::Fp16` is Clang's `__fp16` (Clang identities only): binary16
storage whose values `promote` to `float` before any operation, as integers
promote to `int`, and to `double` as a variadic or unprototyped argument.
Assignment, `++` and compound assignment keep the type and round once. A
parameter or result of type `__fp16` is refused (`Fp16Parameter`,
`Fp16Return`, Clang's "did you forget * ?" errors), as is `_Complex __fp16`
(`ComplexFp16`). GCC provides the type only on ARM, so the other identities
keep the name an identifier.

## Type-generic bit builtins (2026-10-29)

The type-generic bit builtins (`src/builtins/bits.rs`) have the closed type
rule `TypeRule::GenericBit` and the operation
`BuiltinOperation::GenericBit(GenericBit)`, and retain a checked instance.
`semantic_analysis/builtins/bits.rs` checks the operand by the identity's
rules (`CompilerConfiguration::bit_builtin_rules`), converts a result for
zero to `int` and leaves a rotation count its own type, and records the
operation type whose width the call computes at: the operand's lvalue type,
or an `unsigned _BitInt(1)` for Clang's `bool`, or a `_BitInt` of a
narrower bit-field's width under GCC's rules. The result is `int`,
`unsigned int`, `bool` or the operand's type. Calls of constant operands
fold at any width (`generic_bit_value`, through
`WideIntegers::bit_operation` for the limbs of a value of more than 128
bits), as does the emission evaluator's condition folding. The rules, the
probed compiler behaviour and the deviations are in
[language-standards.md](language-standards.md#type-generic-bit-builtins-and-stdbith-2026-10-29).

## Inferred declarations (2026-10-31)

A C23 `auto` or GNU `__auto_type` declarator (`inference.rs`) reverses the
usual order: `Work::InferDeclarator` checks the declaration's form and
analyzes the initializer first, under the same elision, dead-code and
initializer-value state `Work::InitializeDeclaration` sets, but with no
reference owner, since no binding exists yet. `Work::InferType` reads the
analyzed expression's type after lvalue conversion and decay (Clang keeps
`_Atomic`) and matches Clang's pointer and function derivations;
`Work::Qualify` adds the written qualifiers, and the ordinary
`Work::DeclarationDeclarator` and `Work::Bind` steps type and bind the
declarator. `Work::InferInitialization` then records the initializer and
queues `Work::InitializeDone` without analyzing it again. References made
while a static or thread-local object's initializer was analyzed are given
to the bound object (`Analyzer::claim_references`), so entity emission
keeps what they name, and `Analyzer::initializing_static` answers from the
pending declaration's specifiers until it is bound. A use of the name in its
own initializer is checked against the stack of pending inferences
(`Analyzer::inferred_self_reference`): a binding made inside the initializer
may shadow it; an outer one, or none, is the self-reference C23 forbids,
which only GCC's `__auto_type` allows. `language-standards.md` ("Type
inference") lists each identity's constraints.

## `__extension__` scopes (2026-12-06)

GCC and Clang silence what only `-pedantic` reports inside an `__extension__`
operand and inside a declaration whose specifiers it marks. The analyzer
keeps both as one scope on two counters (`Analyzer::under_extension`):
`enter_expression` counts an operand until `leave_expression`, and
`enter_extension_chain` counts a marked declaration, member declaration,
`_Static_assert` or function definition until its `Work::LeaveExtension`,
which the work stack runs after the declaration's own work: a function's
body, a member's declarators and bit-field width, an assertion's expression.
Nothing feeds back into the parser, which keeps its own depth for the syntax
it reports.

Every extension report of the analyzer passes that scope:

- `Analyzer::report_extension` and `report_extension_since` wrap the
  context's reports of the same names, and the reports with words of their
  own (`report_pedantic_extension`, the variable length array before C99,
  GCC's `-Wformat` pedantry) ask `under_extension` themselves.
- `group_diagnostic` drops a diagnostic whose group only `-pedantic` enables
  (`DiagnosticGroup::pedantic_only`): the groups that are off by default,
  and under GCC's rules the ordered comparison of function pointers.
- Reports that Clang makes by default stay under its rules
  (`gcc_under_extension`, and `flexible_extension`'s rule set): a typedef
  redefinition, a qualified function type, a structure with a flexible array
  member nested in a structure.
- Two of GCC's refusals depend on the same flag and so on the scope: a comma
  in a static initializer is taken only while GCC is pedantic
  (`gcc_comma_initializer` in `comma_initializers.rs`, which follows the
  tree GCC's folder leaves: a comma at the head, one folded away, one left
  under an operator, and the question whether it is nonzero), and an empty
  initializer for an array of unknown size is refused only then. So does
  the pedantry of GCC's `-Wformat`. All three ask GCC's `pedantic` flag, not
  the extension policy a pragma adjusts: `Context::gcc_pedantic_at` is the
  command line's flag (`CompilerConfiguration::gcc_pedantic_flag`) or one a
  `warning` or `error` pragma naming `-Wpedantic` set, which `ignored` and
  `pop` leave set, and either scope clears it, an operand that encloses the
  declaration included.
- GCC restores the flag it saved where an `__extension__` ends, so a pragma
  inside one sets the flag up to that end only. In a unit where a pragma
  sets the flag, the parser records where each of its `__extension__` scopes
  starts and ends (`Parser::set_pedantic_suppression`,
  `Context::set_extension_marks`), and `gcc_pedantic_at` decides by the
  place of the source among those marks rather than by the analyzer's
  counters: a pragma counts where it stands in the innermost mark that
  holds the source, or at file scope when none does. Three things follow
  the same record: no `-Wpedantic` report is made at file scope while the
  flag is restored clear (`gcc_pedantic_restored_clear`), but one an option
  the command line turned on by its own name asks for (`-Wpointer-arith`,
  `-Wlong-long`); the reports GCC
  makes by the flag alone come back inside a mark after a pragma there
  (`gcc_pedantic_set_inside_mark`, for syntax of GNU origin); and a popped
  pragma after `-pedantic-errors -Wno-pedantic` leaves the reports the
  errors the command line asked for (`pragma_diagnostic_pop`). Each pragma
  that sets the flag is placed once in the mark that holds it, as the
  parser starts and ends the marks (`DiagnosticPragmas::place_raises`), so
  a lookup reads no earlier pragma again.
- GCC leaves `-Wvla` and `-Wdeclaration-after-statement` alone inside
  `__extension__`, so the variable length array and the parser's mixed
  declarations go to the context even there
  (`report_extension_under_gcc_option` with `inside_mark`,
  `report_extension_inside_mark`), which reports them only under the GCC
  identity and only where the option itself is on. For these two options the
  context follows GCC's option variable and classification through the
  pragmas as well (`gcc_option_severity`, `GccOptions` in
  `context/diagnostic_pragmas.rs`), in every mode: from C99 on the syntax is
  the mode's own and only the option on by name reports it.

A report made after the scope ends is not silenced, which is how both
compilers behave: the conversion of an operand's value by an initialization
or `return`, an enumerator's value, an array bound, and a structure's
flexible array forms under a marked member. `language-standards.md`
("`__extension__`") holds the matrix, probed against GCC 14.2 and Clang 23.1,
and `tests/fixtures/extension_marks/matrix.tsv` the sources, which
`tests/integration/extension_marks.rs` runs under both identities.

## GCC scalar storage order (2026-12-10)

GCC's `scalar_storage_order` attribute, `#pragma scalar_storage_order` and
`-fsso-struct` give a structure or union a byte order for its scalars, under
the GCC identity only (`language-standards.md`, "Scalar storage order", holds
GCC's rules as verified and where bcc differs). Every bcc target is
little-endian, so one fact is retained per record:
`Tag::reverse_storage`, set where the definition begins
(`attributes/storage_order.rs`) from the last attribute of the definition,
else the pragma in effect at the definition's end
(`Context::storage_order_pragmas`, by output-token ordinal like `#pragma
pack`), else `CompilerConfiguration::big_endian_records`. Layout does not
read it: sizes, alignments and member offsets, bit offsets included, are
those of the native record.

GCC makes the order part of a type; a record type and each array type of a
member whose innermost element is a scalar wider than a byte carry it. bcc's
records are nominal and its array types hash-consed and shared, so the order
is a fact of an expression instead, `ExpressionInfo::reverse_storage`
(`expressions/storage_order.rs`), a `ReverseFact` packed in one byte:

| Fact | Set for | Used by |
| --- | --- | --- |
| `Scalar` | a member of a reverse record with an integer, `_Bool`, enumeration, floating or complex type, bit-fields included; a subscript of a reverse `Array` whose result is such a scalar; `*` and `[]` of a `Pointer` that folds (`Fold::Reverse`); a part of a reverse complex scalar (its address allowed, as GCC takes it) | lowering reverses the access; `&` of a member or array subscript is an error |
| `Array { reverse, fold, indirect }` | an array member of a reverse record whose innermost element is neither a record nor one byte; a subscript of a reverse `Array` whose result is an array; `*` and `[]` of a `Pointer` to an array (`indirect`, but for `*&x`, which GCC folds to `x`) | subscripts read reverse storage when `reverse`; decay and `&` warn when `reverse` and not `indirect`, as GCC's decay of `*p` takes back `p` |
| `Pointer { to_reverse_array, fold }` | `&` of an `Array`; the decay of an `Array`; `+` and `-` with an integer; casts, conditionals, comma and statement expressions (`fold` unknown) | `*` and `[]` reach the `Array` or `Scalar` again |

`to_reverse_array` is GCC's type: the pointer points to an array whose
type is in reverse order, which conditionals (both arms so, or one a null
pointer constant), comma and statement expressions keep; a conditional
whose arms point to arrays of the two orders, whose GCC type is the
composite of both, is refused (`ReverseStorageType`). `fold` is what an
indirection to a scalar reached from the pointer reads, which GCC decides
by folding (`fold_indirect_ref_1` in `fold-const.cc`): the pointer folds
back to an element of a reverse array of that scalar when it is the
array's address moved by integer constants (`Fold::Reverse`: `*(s.a + 1)`
is `s.a[1]`); a pointer into a reverse array of arrays never folds to the
scalar (`Fold::Native`: `**(s.m + 1)` is read in the target's order, while
`**&s.m[1]` folds); and an offset that is no integer constant, or a cast,
conditional, comma or statement expression on the way, leaves it to GCC's
folder (`*(s.a + i - i)` and `*(0, s.a)` fold, `*(s.a + i)` and `*(i,
s.a)` do not, and a cast folds only to the element's very type, typedef
name included), so bcc refuses such an access (`ReverseStorageFold`).
Every other operator starts from a fresh record and loses the fact, as a
declared pointer has no order in GCC. The array operand of a subscript
does not decay for this purpose (`type_binary` clears the fact on the copy
it converts), so `s.a[i]` neither warns nor loses the order. Where GCC's
type would carry the order into a declaration, `__typeof__` of a reverse
`Array` or of a `Pointer` to one (`finish_typeof`) and `__auto_type` from
such a pointer (`infer_type`), bcc reports `ReverseStorageType`; a typedef
of a record type naming another order than the record's is
`UnsupportedScalarStorageOrder`.

Diagnostics, all in GCC's words: `ReverseStorageAddress` (error, `&` of a
`Scalar`); `ReverseStorageArrayAddress`, `StorageOrderPunning` (a union
member whose record type, through arrays, has another order than the union,
at completion) and `StorageOrderConversion` (an assignment-like conversion
between pointers when exactly one pointee is a reverse record or the source
is a `Pointer` to a reverse array; not for a null pointer constant, an argument of a
library builtin or a call's result) under the new warning group
`-Wscalar-storage-order`; `ReverseStorageAtomic` and
`ReverseStorageExtended` (errors where a member access designates an atomic
scalar or an x87 `long double` in reverse order, which GCC refuses or does
not implement); `ReverseStorageFold` (error, an access GCC's folding
decides).

Initializer plans carry the order to lowering: a `Container` and a `Site`
(`initializers/plan.rs`) know whether the container stores its scalars
reversed (a record by its own flag, an array by its container's), and
`InitOperation::Store::reverse` is set for a scalar GCC reverses there. A
static scalar in a reverse container, a pointer included, takes only an
arithmetic constant: an address constant is `NonConstantInitializer`, as GCC
cannot emit a relocation in reverse order; so is one that a cast to a
reverse union gives its member (`check_static_union_cast`). A static scalar initialized by a
compound literal of its type is stored as a value, not copied as the
literal's bytes, in a reverse container. String literals are stored as GCC
stores them, in the target's order whatever the array's element type.
Constant evaluation reads retained values, never bytes, so a folded read of a
`const` member is the value the initializer stored.

## C23 enumerations (2026-12-12)

`enumerations.rs` owns enumeration specifiers: `Analyzer::enum_specifier`
declares or finds the tag, `enum_underlying` takes a fixed underlying type
once its type name is typed, `enum_member` and `enumerator_done` give each
enumerator its value and type, and `complete_enumeration` ends the list.
The retained `Tag` keeps the fixed type in `underlying` and the members
with their values, in declaration order, in `enumerators` (`None` until
the enumeration is defined). A fixed enumeration sets `compatible` to its
underlying scalar, `complete` and its layout at the `:`, before its
members, so everything that reads an enumeration through its compatible
type (promotions, usual arithmetic conversions, `integer_type`, layout,
lowering's `scalar_repr`, debug types) handles it unchanged, and
`UnmodeledType::FixedEnum` is gone. A fixed type of `bool` converts by
truth: `Analyzer::converts_as_bool` replaces the `Scalar::Bool` test at the
constant conversion sites, and `takes_pointer_truth` at the assignment and
initializer constraints for a pointer or `nullptr` source, under GCC's
rules only. `promote_width` now promotes an enumeration as its compatible
type, so a packed one or one fixed below `int` promotes to `int`.

Each enumerator of a fixed enumeration has the enumeration's type and is
checked against the underlying type (`EnumeratorUnderlyingRange`, GCC's
value range or Clang's significant bits). Without a fixed type, a value
outside `int` types its enumerator by its expression (or the previous
enumerator's type, widened) while the list is open; when the list ends,
`give_enumerators_their_type` gives each such binding the enumeration's
type and its value the compatible type's width, as C23 §6.7.3.3p15 and
both compilers in every revision do. The new diagnostics are
`InvalidEnumUnderlyingType`, `EnumUnderlyingMismatch`, `EnumFixedMismatch`
and `MisplacedEnumUnderlyingType`; an enumerator whose value changes in a
redefinition stays `DuplicateDeclaration` under GCC's rules.

`TypeInterner::corresponding_enumerations` compares two enumerations of
one tag for C23 compatibility and for a redefinition (`Correspondence::Same`
compares the underlying types by identity). A redefinition in the tag's
scope takes the record path: `tag` creates a new tag recorded in
`tag_redefinitions`, an enumerator that the first definition declared with
the same value is not bound again (`redeclared_enumerator`), and
completion either aliases the new tag to the first or reports
`TagRedefinition`. An enumeration with a fixed type is complete before it
is defined, so `tag` asks whether its `enumerators` are set, not whether it
is complete, before treating a list as a redefinition.

A review round added: enumerator values are checked against a fixed
underlying type by `fits_underlying` over the whole 128-bit range and
incremented in that type, so an implicit value past its maximum is
`EnumeratorUnderlyingRange { implicit: true }`; a wide value of an
enumeration without a fixed type is incremented exactly and typed by
`wide_enumerator_type`, which never picks a type that does not hold it.
While a definition again is open, `redeclared_enumerators` holds each
constant it declares again with its first type: under GCC's rules the
binding has the in-list type until the list ends, under Clang's a
reference to it is `AmbiguousEnumerator`. `corresponding_enumerations`
takes two opaque fixed enumerations as corresponding, and an opaque one
beside a defined one under Clang's rules only. For records without a
constant layout `TypeInterner::placement_inputs` compares each bit-field's
packing, capped alignment request and typedef alignment beside its placed
alignment. A hardbool tag has neither `underlying` nor `enumerators`, so
none of this treats it as an enumeration.

## GCC hardbool types (2026-12-12)

GCC 14's `hardbool` attribute (`language-standards.md`, "GCC hardbool types",
holds GCC's rules as verified and where bcc differs) is known under the GCC
identity only (`CompilerConfiguration::hardbool`; the 128-bit `Feature` sets
are full). GCC builds an enumeration type for it, and so does bcc
(`attributes/hardbool.rs`): an anonymous complete enum `Tag` whose
`compatible` integer type is the attribute's operand, whose layout is that
type's, and whose `Tag::hardbool` holds the two patterns, extended from the
operand type's width by its signedness. Distinct tags make each such type
distinct and compatible with its operand type, as GCC's are; `_Atomic`,
qualifiers and a typedef's alignment carry over to the new type.

- **Where.** `Work::DeclaredAlignment`, which runs on the finished type of
  every declarator, type name, parameter and member, applies each
  `hardbool` that the declaration writes in source order
  (`Analyzer::hardbool_declaration`), with its diagnostics at the declared
  identifier. A function definition's attribute is the type error
  (`hardbool_function`). The parser keeps the attribute's arguments as one
  comma expression, as for `nonnull`, and the attribute pass analyzes them
  as constant expressions.
- **Values.** `value_conversion` turns the value of every hardbool operand
  into a `_Bool`: an lvalue conversion to `_Bool` for an object, an
  arithmetic conversion to `_Bool` for any other operand (a call's result, a
  cast, an assignment). Every operator, call, store and condition reads that
  `_Bool`, so no rule elsewhere needs to know the type; `_Generic` takes the
  controlling expression's own type instead, and `sizeof` and `__typeof__`
  read no value. Lowering checks the pattern in that conversion.
- **Conversions to it.** `truth_type` makes every folding of a conversion to
  `_Bool` fold one to a hardbool type the same way: a folded value of a
  hardbool type is its truth, 0 or 1, and only the bytes of an object
  (`initializers/bss.rs`, lowering's static scalars) hold the pattern.
  `hardbool_incompatible` reports a pointer, array, function or aggregate
  converted as by assignment, in GCC's words for the site.
- **Refusals.** `++`, `--` and compound assignment of a hardbool object are
  `HardboolFault::Update`, an error: GCC 14 computes them on the pattern. So
  are an array subscript of a hardbool type (`Subscript`), which GCC 14 takes
  as the unchecked pattern, a hardbool parameter of an old-style
  definition (`OldStyleParameter`), whose promoted `int` argument GCC 14
  reads as the pattern, and an atomic builtin on a hardbool object
  (`Atomic`, in `builtins/atomics.rs`), whose results GCC 14 takes from the
  pattern inconsistently. `__typeof__` of a hardbool bit-field is GCC's
  error (`TypeofBitField`).
- **Elsewhere.** `hardbool_tag` reports the attribute on a structure, union
  or enumeration specifier. `_Generic` gives a bit-field narrower than its
  type, and an assignment to one, a type of its own under the GCC identity
  (`generic.rs`). `__builtin_classify_type` classes a hardbool operand by
  its enumeration type. An `asm` `+` operand of a hardbool type is read raw
  (`assembly.rs`). The arguments keep their exact `Integer`, of any width.
- **Bit-fields.** Record completion checks each bit-field of a hardbool type
  (`hardbool_bit_field`): the patterns cut to its width must differ, and a
  written pattern that a signed field changes warns. The member keeps the
  hardbool type; lowering compares a read with the cut patterns.

`SemanticErrorKind::Hardbool(HardboolFault)` holds the attribute's errors and
the refusal; the conversion warning is a `ValueWarning(GccAttributes)`.

## Deprecated, unavailable and discarded declarations (2026-12-12)

`attributes/availability.rs` gives `deprecated` its warning
(`-Wdeprecated-declarations`, on by default in both compilers) and
`unavailable` its error at each use of a function, object, parameter,
typedef, tag, member or enumerator that carries one, in each compiler's words
(`'f' is deprecated: message`), with Clang's note at the attribute
(`'f' has been explicitly marked deprecated here`, at the name for an
unavailable one) or GCC's `declared here` at the latest declaration, or at an
earlier definition (`merge_decls`); GCC notes a tag's declaration but not a
typedef's. Where a declaration's attributes apply, the attribute is recorded
on its entity, tag or member, so a use asks one map, and only once something
in the unit is marked; a redeclaration keeps the marks and moves GCC's note.
An `unavailable` function that is an overload keeps its call contract
(`attributes/overloads.rs`), which reports the candidate a call chooses.

The compilers keep the marks differently. GCC merges every declaration of an
entity into one (`merge_decls`), so a block's `extern` declaration marks the
function for the rest of the unit and an attribute after the definition still
marks it. Clang marks each declaration, which takes the attributes of the one
it redeclares (the latest of the entity in its own scope, or else at file
scope): a block's own declaration marks nothing outside the block. Clang
ignores a GNU `deprecated`, `unavailable` or `warn_unused_result` written
after the definition (`attribute declaration must precede definition`) and
takes a standard one. Clang's enumerator takes its enumeration's marks, its
note naming the enumeration, and Clang reports nothing in a marked
enumeration's body. A message that is not a string is an error in both
compilers; Clang then drops the attribute, and drops one whose string holds a
numeric escape, which it rejects in an unevaluated string. GCC escapes the
control characters of a message and writes other characters as they are.

Clang's `-Wdeprecated` holds `-Wdeprecated-declarations` and
`-Wdeprecated-pragma`, and its `-Wunused` (and so `-Wall`) holds
`-Wunused-value`, which holds `-Wunused-result`; GCC's options hold neither.
A use whose warning is off costs a lookup of the name and nothing more, and a
unit in which nothing is marked costs one flag test per use and declaration.

The places follow each compiler. Clang reports at the name. GCC reports at
its `input_location`: the first token of the line its lexer has read last (one
token past a name it looks up, none past a member's name, the token after a
declarator for a typedef or tag in the specifiers), unless the name after a
structure's, union's or enumeration's keyword, or an enumerator's name, came
later on that line. GCC's `In function` line names the function it compiles,
which a diagnostic's own place may precede (`SemanticError::function_anchor`).

Neither compiler exempts `sizeof`, `typeof`, `_Generic` or code that does not
run. Clang leaves out a use inside a declaration that is deprecated or
unavailable (its specifiers, judged by the first declarator, its declarator
and initializer, a function's definition, a record's members): a deprecated
use there, or an unavailable one inside an unavailable declaration
(`ShouldDiagnoseAvailabilityInContext`), and reports a typedef or tag in a
declaration's specifiers once, after its declarator. GCC reports such a type
for each declarator, unless the specifiers or the GNU attributes after that
declarator say `deprecated` (or `unavailable`, which silences both), and
always in a parameter, a member, a type name or a definition's specifiers; it
reports a use inside a deprecated function. A standard attribute after a
function's parameters appertains to the type, which neither compiler marks.

`attributes/discard.rs` gives `nodiscard` and `warn_unused_result` their
warning for a call whose value a statement, a comma's left operand, a `for`
clause or a statement expression's statement discards. The check runs only
once a function or tag is marked, apart from the value warnings
(`-Wunused-value`), so it adds nothing to a unit without the attributes; it
looks at each expression once, through commas, casts and selections. Both
compilers look into the operand a `_Generic` or `__builtin_choose_expr`
selects; Clang also into a comma's left operand that runs only conditionally,
GCC into a comma's left operand inside `sizeof` and `typeof` and into the arm
of a conditional with a constant condition (`c_fully_fold`). Both warn of
either attribute on a function returning `void` and ignore it. Clang
(`DiagnoseNoDiscard`) reports at once, a macro's body included, at the
callee, a cast around the call at its `(`, under `-Wunused-result` for a
function (`ignoring return value of function declared with 'nodiscard'
attribute`, the spelling as written, `gnu::` included) or `-Wunused-value`
for a returned tag; `-Wunused-value` holds `-Wunused-result`, and a callee
named through `*`, `&` or a pointer object counts, a cast callee does not.
GCC's front end (`maybe_warn_nodiscard`) reports a direct call to a
`nodiscard` function or any call returning a `nodiscard` tag, at the call's
place with its range, through casts to the call's own type, a unary `+`,
commas and a statement expression that holds only the call, with a note at
the function. A cast to `void` silences both. GCC's `warn_unused_result`
warning comes from a pass over its middle end when it compiles (`(void)`
does not silence it, and functions it never lowers say nothing); it is not
modeled, so `__has_attribute(warn_unused_result)` stays 0 under GCC's
identity.

GCC's `-Wswitch-bool` (`statements/switch_warnings.rs`) asks as it finishes a
`switch` whose condition is a `_Bool` or, after its commas, a comparison,
`!`, `&&` or `||` that did not fold, and was not cast to an integer type at
its start: it warns at the keyword when a `case` lies outside `0` and `1`,
or when `0`, `1` and `default` are all there (`c_do_switch_warnings`). A
hardbool is a boolean condition; a cast to an integer type keeps a truth
value one, as do `__extension__` and a selection's chosen operand, and only
an integer constant expression folds. Each `case` is converted to the
promoted type before it is compared, so `case 4294967296ULL:` of a `_Bool`
is a `case 0`. With `-Wsystem-headers` GCC reports what a system macro
writes too.
Clang's warns of every boolean condition, as before.

Known differences: GCC underlines a parameter's whole declaration in its
note; bcc points at the name. GCC reports `-Wswitch-bool` after a duplicate
`case` error and for a conditional with truth-valued arms, which bcc leaves
out, and bcc's GCC identity still says `attribute declaration must precede
definition`, which GCC never does. Clang's error for a standard attribute
written where it would mark a type, and its `const`-call warning, are not
given; nor is GCC's middle-end `warn_unused_result`. A use whose lookahead token comes from a
macro takes the invocation's line. The fixtures `sema-deprecated-*`,
`sema-unavailable-*`, `sema-nodiscard-*`, `sema-attribute-options-*` and
`sema-switch-bool-*`, `sema-availability-*`, `sema-attribute-parents*`
and `sema-nodiscard-select-*` match GCC 14.2 and Clang 23.1.5 byte for
byte.
