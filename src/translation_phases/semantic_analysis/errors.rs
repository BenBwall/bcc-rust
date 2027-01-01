//! Phase-7 constraints and source-backed semantic diagnostics.
//! C99: diagnostic requirement §5.1.1.3p1, p. 11; PDF p. 23.

use std::fmt;

use super::{
    always_nonnull::NonnullNote,
    bool_operation::BoolOperationRule,
    main_function::MainRule,
    unused::UnusedRule,
};
use crate::{
    diagnostics::{
        Diagnostic,
        Explanation,
        FixItPlace,
        ToDiagnostic,
        TreatedAsError,
        format_in,
        quote_spelling,
    },
    translation_phases::{
        Context,
        ErrorSeverity,
        GetPosition,
        GetSeverity,
        GetSourceVectors,
        SourcePosition,
        SourceVectors,
    },
    util::{
        bump::Bump,
        string_cache::StringCacheId,
    },
};

/// Semantic error with primary and optional prior-declaration provenance.
/// C99: §5.1.1.3p1, p. 11; PDF p. 23.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SemanticError {
    pub(crate) extension_severity: Option<ErrorSeverity>,
    /// GCC's format names `-Werror=pedantic` after this `-pedantic` report,
    /// which `-Werror`, `-Werror=pedantic` or a diagnostic pragma made an
    /// error ([`Context::report_gcc_tagged_extension`]).
    pub(crate) gcc_werror:         bool,
    pub(crate) kind:               SemanticErrorKind,
    pub(crate) source_vectors:     SourceVectors,
    pub(crate) name:               Option<StringCacheId>,
    pub(crate) previous:           Option<SourceVectors>,
    /// The operands Clang underlines with `~` beside the caret, where a
    /// macro wrote them if one did; empty when there are fewer.
    pub(crate) highlights:         [SourceVectors; 2],
    /// The range reported, before it was moved to a place in a file: where
    /// a macro's body wrote it, which GCC reports and Clang notes, and the
    /// order of its tokens. Empty when it is `source_vectors`.
    pub(crate) origin:             SourceVectors,
    /// Where it falls among the other diagnostics.
    pub(crate) order:              ReportOrder,
    /// The parameter an argument converts to, which Clang notes after a
    /// diagnostic of the conversion.
    pub(crate) parameter:          Option<ParameterNote>,
    /// The notes that follow it, in order.
    pub(crate) related:            RelatedNotes,
    /// The edit Clang suggests for a conversion it refuses.
    pub(crate) fix_it:             Option<ConversionFixIt>,
    /// A place in the function GCC is compiling, which its `In function`
    /// line names, for a diagnostic at its `input_location` that lies before
    /// the function's name (the first token of a definition's line); empty
    /// when the place itself says.
    pub(crate) function_anchor:    SourceVectors,
}

/// The edit Clang suggests for a conversion it refuses, which its words
/// name: `&` or `*` before the value, with parentheses around a value that
/// needs them, or the removal of the value's own `&` or `*`
/// (`ConversionFixItGenerator::tryToFixConversion` in `SemaFixItUtils.cpp`).
/// C99: §6.5.16.1p1, p. 92; PDF p. 104.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConversionFixIt {
    pub(crate) value: SourceVectors,
    pub(crate) edit:  ConversionEdit,
}

/// What [`ConversionFixIt`] does to the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConversionEdit {
    /// Writes the operator before the value.
    Prefix(&'static str),
    /// Writes the operator and `(` before the value and `)` after it.
    Parenthesize(&'static str),
    /// Removes the value's first token, its unary `&` or `*`.
    RemoveOperator,
}

/// Up to three notes that follow a diagnostic, each a place and its words,
/// as Clang writes `note:` lines after the warnings of its analyses, and
/// up to three edits Clang suggests with them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct RelatedNotes {
    pub(crate) notes: [Option<(SourceVectors, StringCacheId)>; 3],
    pub(crate) edits: [Option<NoteEdit>; 3],
}

/// An edit Clang suggests with the note `note` of [`RelatedNotes`], which
/// it prints under the note's source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NoteEdit {
    pub(crate) note:  u8,
    pub(crate) place: FixItPlace,
    pub(crate) text:  EditText,
}

/// The text of a [`NoteEdit`]: a byte, where a string would add sixteen to
/// every diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditText {
    /// A removal.
    Nothing,
    /// The condition `0` or `1`.
    Zero,
    One,
    /// The statements Clang suggests before a label control falls into.
    FallthroughAttribute,
    FallthroughStandardAttribute,
    Break,
    /// An initializer: ` = 0`, ` = 0.0` or ` = '\0'`.
    IntegerInitializer,
    FloatingInitializer,
    CharacterInitializer,
}

impl EditText {
    pub(crate) const fn text(self) -> &'static str {
        match self {
            | Self::Nothing => "",
            | Self::Zero => "0",
            | Self::One => "1",
            | Self::FallthroughAttribute => "__attribute__((fallthrough)); ",
            | Self::FallthroughStandardAttribute => "[[fallthrough]]; ",
            | Self::Break => "break; ",
            | Self::IntegerInitializer => " = 0",
            | Self::FloatingInitializer => " = 0.0",
            | Self::CharacterInitializer => " = '\\0'",
        }
    }
}

/// Where the declaration of a call's function declares the parameter an
/// argument converts to, and its name, for Clang's `note: passing argument
/// to parameter here` (`InitializationSequence::PrintInitLocationNote` in
/// `SemaInit.cpp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ParameterNote {
    pub(crate) site: SourceVectors,
    pub(crate) name: Option<StringCacheId>,
}

/// Where a diagnostic falls among the others, which the reporter prints in
/// source order: GCC reports some warnings later than the place they name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ReportOrder {
    /// At the place it names.
    #[default]
    AtSite,
    /// At this token, the closing brace of the scope GCC reports it on
    /// leaving (`pop_scope` and `finish_function` in `c-decl.cc`).
    After(SourceVectors),
    /// After the whole unit, which GCC reports once it has parsed
    /// (`c_parse_final_cleanups` in `c-decl.cc`, `analyze_functions` in
    /// `cgraphunit.cc`).
    UnitEnd,
    /// At the place it names among semantic analysis's own diagnostics, but
    /// reported once the token after this closing brace was read, as Clang
    /// reports a scope's unused declarations on leaving it
    /// (`Sema::ActOnPopScope`) and a function's end
    /// (`Sema::ActOnFinishFunctionBody`) after its parser consumed the
    /// brace: a directive between the brace and the next token is reported
    /// first.
    Reached(SourceVectors),
    /// At `place`, the closing brace of a function, among semantic
    /// analysis's own diagnostics, and reported once the token after
    /// `closing`, that brace as the parser read it, was read: Clang's
    /// warnings that wait for the end of their function
    /// (`AnalysisBasedWarnings::IssueWarnings`).
    FunctionEnd {
        place:   SourceVectors,
        closing: SourceVectors,
    },
    /// At the place it names among semantic analysis's own diagnostics, but
    /// reported after the whole unit (`Sema::ActOnEndOfTranslationUnit`).
    SiteAtUnitEnd,
    /// Reported at the place it names, though analysis found it before or
    /// after the diagnostics around that place: a `#pragma pack` read before
    /// analysis starts, a check made once the unit is analyzed.
    AtOwnPlace,
    /// Reported where the main file ends, though it names an earlier place:
    /// a `#pragma pack(push)` never popped
    /// (`Sema::DiagnoseUnterminatedPragmaAlignPack`).
    AtMainFileEnd,
    /// At the place it names among semantic analysis's own diagnostics, but
    /// reported once this token was read: GCC places a deprecated name's use
    /// at the first token of its line (`input_location`), and reports it
    /// after whatever the lexer reported up to the name.
    ReadAt(SourceVectors),
    /// At the place it names, but reported once this token, the end of the
    /// value it converts, was read, as the compilers check an assignment's
    /// or initializer's conversion after parsing the value: what the
    /// preprocessor reported within the value, such as a string
    /// concatenation's fault, comes first. The diagnostics found after it
    /// come no earlier.
    AfterRead(SourceVectors),
}

/// What an excess initializer element lies beyond, as GCC and Clang word it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InitializedObject {
    Array,
    Struct,
    Union,
    Vector,
    Scalar,
}

/// The errors bcc reports with `cl`'s code and words
/// ([`SemanticErrorKind::ClError`]). Microsoft Learn: "Compiler Error C2039",
/// "Compiler Error C2063", "Compiler Error C2084", "Compiler Error C2100",
/// "Compiler Error C2106", "Compiler Error C2197", "Compiler Error C2198",
/// "Compiler Error C2703", "Compiler Error C2705".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClErrorCode {
    /// C2039: `'y': is not a member of 'S'`, with a note at the tag.
    NotAMember,
    /// C2063: `'x': not a function`.
    NotAFunction,
    /// C2084: `function 'int f(void)' already has a body`, with a note at
    /// the first definition.
    AlreadyHasBody,
    /// C2100: `you cannot dereference an operand of type 'int'`.
    Indirection,
    /// C2106: `'=': left operand must be l-value`.
    LeftOperand,
    /// C2197: `'int g(int)': too many arguments for call`.
    TooManyArguments,
    /// C2198: `'int g(int,int)': too few arguments for call`.
    TooFewArguments,
    /// C2703: `illegal __leave statement`.
    IllegalLeave,
    /// C2705: `'label': illegal jump into '__try' scope`.
    IllegalJumpIntoScope,
}

impl ClErrorCode {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            | Self::NotAMember => "C2039",
            | Self::NotAFunction => "C2063",
            | Self::AlreadyHasBody => "C2084",
            | Self::Indirection => "C2100",
            | Self::LeftOperand => "C2106",
            | Self::TooManyArguments => "C2197",
            | Self::TooFewArguments => "C2198",
            | Self::IllegalLeave => "C2703",
            | Self::IllegalJumpIntoScope => "C2705",
        }
    }
}

/// Symbolic semantic diagnostic, independent of rendered text.
/// C99: §6.7p3-4, p. 97; PDF p. 109; subsidiary constraints are cited below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SemanticErrorKind {
    /// Pointer constraints diagnosed with Clang's group/default severity.
    /// C99: §6.5.16.1p1, p. 92; PDF p. 104; §6.5.9p2, p. 86; PDF p. 98;
    /// §6.5.8p2, p. 85; PDF p. 97; §6.5.2.2p2,p7, pp. 71-72; PDF pp. 83-84;
    /// §6.8.6.4p3, p. 139; PDF p. 151; §6.7.8p11, p. 126; PDF p. 138.
    PointerConstraint(crate::configuration::DiagnosticGroup),
    /// Additional constant forms under C99 §6.6p10, p. 96; PDF p. 108.
    FoldedArrayBound,
    FoldedIntegerConstant,
    NullPointerArithmetic,
    /// C99: §6.10.6p1, p. 159; PDF p. 171; GCC/MSVC pragma extension.
    PragmaPackMalformed,
    PragmaPackPopEmpty,
    PragmaPackPopNameAlignment,
    PragmaPackUnterminated,
    PragmaPackShow(u32),
    /// `-fpack-struct` packs every structure, so a pack pragma does nothing.
    PragmaPackIgnored,
    /// C99: §7.15p3, p. 249; PDF p. 261.
    InvalidVaList,
    /// C99: §7.15.1.1p2, pp. 249-250; PDF pp. 261-262.
    InvalidVaArgType,
    /// C99: §7.15.1.4p4, p. 251; PDF p. 263; diagnosed UB.
    VaStartOutsideVariadic,
    /// C99: §7.17p3, p. 254; PDF p. 266.
    InvalidOffsetof,
    /// C99: §6.9.1p2, p. 141; PDF p. 153.
    InvalidFunctionDefinition,
    /// C99: §6.9.1p4, p. 141; PDF p. 153.
    FunctionDefinitionStorage,
    /// C99: §6.7.1p5, p. 98; PDF p. 110 forbids static on a block-scope
    /// function. GNU nested definitions have no linkage, so GCC rejects
    /// extern on them too.
    /// GNU extension: GCC manual, "Nested Functions".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Nested-Functions.html>
    NestedFunctionStorage,
    /// GNU: a nested definition inside a parameter declaration of a
    /// definition, which GCC accepts and bcc does not analyze.
    NestedFunctionInParameter,
    /// GCC: a local register variable's label names no register.
    /// GNU extension: GCC manual, "Local Register Variables".
    InvalidRegisterName,
    /// Clang: a local register variable's label names no register.
    /// GNU extension: GCC manual, "Local Register Variables".
    UnknownRegisterName,
    /// GCC: a local register variable's register is one the x86-64 target
    /// cannot access without APX or AVX-512.
    InaccessibleRegister,
    /// GCC: a local register variable's register cannot hold a variable.
    RegisterNotGeneral,
    /// GCC: a local register variable's register cannot hold its type, as
    /// `%xmm16`-`%xmm31` hold a 16- or 32-byte value only with AVX-512VL.
    RegisterUnsuitableType,
    /// GCC: a global register variable has an initializer.
    /// GNU extension: GCC manual, "Global Register Variables".
    GlobalRegisterInitializer,
    /// GCC: a global register variable names an x87 stack register.
    GlobalRegisterStack,
    /// GCC's warning for a global register variable in a register a call
    /// may change.
    GlobalRegisterCallClobbered,
    /// GCC's warning for a register two global register variables name.
    GlobalRegisterShared,
    /// Clang: a global register variable's register is one the target
    /// allocates; x86-64 reserves only the stack and frame pointers.
    GlobalRegisterUnsuitable,
    /// Clang: a global register variable is no integer or pointer.
    GlobalRegisterType,
    /// Clang: a global register variable's size is not its register's.
    GlobalRegisterSize,
    /// C99: §6.9.1p3, p. 141; PDF p. 153.
    IncompleteFunctionReturn,
    /// C99: §6.9.1p5-6, p. 141; PDF p. 153.
    InvalidDefinitionParameterList,
    /// C99: §6.9.1p5, p. 141; PDF p. 153.
    UnnamedDefinitionParameter,
    /// C99: §6.7.5.3p4, p. 118; PDF p. 130.
    IncompleteDefinitionParameter,
    /// C99: §6.7.5.2p4, pp. 116-117; PDF pp. 128-129.
    DefinitionStarArray,
    /// C99: §5.1.2.2.1p1, p. 12; PDF p. 24.
    Main(MainRule),
    /// C99: §5.1.1.3p1, p. 11; PDF p. 23.
    Unused(UnusedRule),
    /// C99: §6.5.3.3p4, p. 79; PDF p. 91.
    BoolOperation(BoolOperationRule),
    /// The words are the diagnostic's name.
    /// C99: §6.3.1.8p1, pp. 44-45; PDF pp. 56-57.
    SignCompare,
    /// `cl`'s C4389: the same of an equality comparison, which `cl` numbers
    /// apart from a relational one.
    SignCompareEquality,
    /// `-Wstrict-prototypes`, `-Wmissing-prototypes` and GCC's
    /// `-Wmissing-declarations`, in the group given, with Clang's note: the
    /// words are the name.
    /// C99: §6.7.5.3p14, p. 119; PDF p. 131; §6.11.6, p. 163; PDF p. 175.
    Prototype(
        crate::configuration::DiagnosticGroup,
        super::prototype_warnings::PrototypeNote,
    ),
    /// GCC: the implicit declaration of a library builtin whose type is not
    /// `int ()`, which keeps the builtin's type.
    /// C99: §6.7.5.3p15, pp. 119-120; PDF pp. 131-132.
    IncompatibleImplicitBuiltin,
    /// Clang's `-Wstring-plus-int`, in its words (the name).
    /// C99: §6.5.6p8, pp. 82-83; PDF pp. 94-95.
    StringPlusInt,
    /// `-Wcast-qual`: a pointer cast that drops a qualifier of the pointed-to
    /// type, in its compiler's words (the name).
    /// C99: §6.5.4p3, p. 81; PDF p. 93; §6.7.3p5, p. 109; PDF p. 121.
    CastQual,
    /// `cl`'s error C2124: an integer constant divided by a constant zero.
    ClDivideByZero,
    /// An error `cl` numbers, reported in its words (the name) under its
    /// identity and formats, where bcc's own words would name the same
    /// violation.
    ClError(ClErrorCode),
    /// `cl`'s code generator's C4715 (some path reaches the end of a
    /// function that returns a value) or C4716 (`always`: no path returns
    /// one); `promoted`, `/WX` made it an error.
    ClReturnFlow {
        always:   bool,
        promoted: bool,
    },
    /// The words are the diagnostic's name.
    /// C99: §6.2.4p2, p. 32; PDF p. 44; §6.3.1.3p3, p. 43; PDF p. 55.
    ValueWarning(crate::configuration::DiagnosticGroup),
    /// A read of a local variable no store may have reached, in Clang's
    /// words, which are the diagnostic's name.
    /// C99: §6.2.4p5, p. 32; PDF p. 44; §6.7.8p10, p. 126; PDF p. 138.
    Uninitialized(crate::configuration::DiagnosticGroup),
    /// C99: §6.5.8p6, p. 86; PDF p. 98.
    TypeLimits(crate::configuration::DiagnosticGroup),
    /// C99: §6.2.1p4, pp. 29-30; PDF pp. 41-42; §6.8.3p3, p. 132; PDF p. 144.
    ShadowOrBody(crate::configuration::DiagnosticGroup),
    /// C99: §6.5p3, p. 67; PDF p. 79.
    Parentheses(crate::configuration::DiagnosticGroup),
    /// C99: §6.7.5.3p15, p. 118; PDF p. 130.
    KnrPromotedParameter,
    /// A function declarator without a prototype that C23 gives another
    /// meaning, in Clang's words, which are the diagnostic's name; the
    /// prototype it conflicts with, when there is one, is the one `note`
    /// names.
    /// C99: §6.11.6-§6.11.7, p. 163; PDF p. 175 (obsolescent features).
    DeprecatedNonPrototype,
    /// A pointer that is never null compared with a null pointer or
    /// converted to `_Bool`, or a null argument for a `nonnull` parameter,
    /// in the words that are the diagnostic's name; the note says what is
    /// at `previous`.
    /// C99: §6.3.2.3p3, p. 47; PDF p. 59; §6.5.9p6, p. 87; PDF p. 99.
    /// GNU extension: GCC manual, "Common Function Attributes", nonnull.
    Nonnull(crate::configuration::DiagnosticGroup, NonnullNote),
    /// Clang's call with another number of arguments than the parameters
    /// of the definition without a prototype, in its words, which are the
    /// diagnostic's name.
    /// C99: §6.5.2.2p6, p. 71; PDF p. 83.
    CallArgumentCount,
    /// C99: §6.8.4.2p5, p. 134; PDF p. 146.
    SwitchCases(crate::configuration::DiagnosticGroup),
    /// C99: §6.9.1p12, p. 142; PDF p. 154.
    ReturnFlow(crate::configuration::DiagnosticGroup),
    /// A `case` or `default` label the code before it can fall through
    /// into, or a `fallthrough` statement that precedes no such label, as a
    /// warning of its group; the words are the diagnostic's name, and the
    /// earlier place is the label GCC's note names.
    /// C99: §6.8.4.2p7 (example), p. 135; PDF p. 147.
    /// C23: §6.7.13.6p1,p3, pp. 146-147; PDF pp. 159-160.
    Fallthrough(crate::configuration::DiagnosticGroup),
    /// A `fallthrough` statement where none may be, as an error; the words
    /// are the diagnostic's name.
    /// C23: §6.7.13.6p1, p. 146; PDF p. 159.
    FallthroughPlacement,
    /// A `musttail` attribute Clang rejects, or a call it cannot make a
    /// tail call; the words are the diagnostic's name.
    /// Clang extension: Clang Attributes Reference, `musttail`.
    MustTail,
    /// GCC 14's syntax error at a `return` after a GNU attribute list that
    /// opens a block item, which GCC parses as a declaration's; the words
    /// are the diagnostic's name.
    /// GNU extension: GCC manual, "Statement Attributes".
    GccStatementAttributes,
    /// The words are the diagnostic's name.
    /// C99: §6.7.8p21, p. 127; PDF p. 139.
    MissingFieldInitializer,
    /// A format string that does not match its call, in the group's words,
    /// which are the diagnostic's name; the earlier place, when there is
    /// one, is the one `note` names.
    /// C99: §7.19.6.1p2,p9, pp. 274, 280; PDF pp. 286, 292;
    /// §7.19.6.2p2,p13, pp. 282, 287; PDF pp. 294, 299.
    Format(
        crate::configuration::DiagnosticGroup,
        super::format::FormatNote,
    ),
    /// A GNU `format` attribute whose operands do not fit its function, in
    /// the compiler's words, which are the diagnostic's name.
    /// GNU extension: GCC manual, "Common Function Attributes", `format`.
    FormatAttribute,
    /// GCC: a GNU `format` attribute without three operands, the count it
    /// has; the words are the diagnostic's name.
    FormatAttributeCount(u8),
    /// C99: §6.9.2p3, p. 143; PDF p. 155.
    IncompleteInternalTentative,
    /// C99: §6.9p3,p5, p. 140; PDF p. 152.
    DuplicateDefinition,
    /// C99: §6.9.2p2, p. 143; PDF p. 155.
    TentativeArrayAssumedOne,
    /// C99: §6.9.2p2, p. 143; PDF p. 155.
    IncompleteTentativeDefinition,
    /// A function with internal linkage used but not defined: the
    /// constraint's error, or the warning of a group, at the declaration.
    /// C99: §6.9p3, p. 140; PDF p. 152.
    UndefinedInternal(Option<crate::configuration::DiagnosticGroup>),
    /// C99: §6.9p3, p. 140; PDF p. 152.
    UnusedStaticFunction,
    /// C99: §6.7.4p3, p. 112; PDF p. 124.
    InlineInternalReference,
    /// C99: §6.7.4p3, p. 112; PDF p. 124.
    InlineStaticObject,
    /// `return` with a value in a function returning `void`, under
    /// `-Wreturn-mismatch`; the name is the function's.
    /// C99: §6.8.6.4p1, p. 139; PDF p. 151.
    VoidReturnMismatch,
    /// `return;` in a function returning a value, under
    /// `-Wreturn-mismatch`; the name is the function's.
    /// C99: §6.8.6.4p1, p. 139; PDF p. 151.
    ReturnMismatch,
    /// A call to an undeclared identifier, which declares it as C89 did,
    /// under `-Wimplicit-function-declaration`.
    /// C99: §6.5.1p2, p. 69; PDF p. 81; C89 §3.3.2.2 declared it
    /// `extern int f();`.
    ImplicitFunctionDeclaration,
    /// Declaration specifiers without a type specifier, under
    /// `-Wimplicit-int`; the name is the declared one.
    /// C99: §6.7.2p2, p. 99; PDF p. 111.
    ImplicitInt,
    /// A function definition's declaration specifiers without a type
    /// specifier, under `-Wimplicit-int`.
    /// C99: §6.7.2p2, p. 99; PDF p. 111.
    ImplicitIntReturn,
    /// An unnamed prototype parameter whose specifiers name no type
    /// (`int f(const);`), under `-Wimplicit-int`.
    /// C99: §6.7.2p2, p. 99; PDF p. 111.
    ImplicitIntTypeName,
    /// An identifier-list parameter without a declaration, under
    /// `-Wimplicit-int`; the name is the parameter's.
    /// C99: §6.9.1p6, p. 141; PDF p. 153.
    ImplicitIntParameter,
    /// A nonempty identifier list in a function declarator that is no
    /// definition, under GCC's `-Wdeclaration-missing-parameter-type`.
    /// C99: §6.7.5.3p3, p. 118; PDF p. 130.
    DeclarationMissingParameterType,
    /// Clang: implicit int in C23, an error no option controls.
    /// C23: §6.7.3.1p2, p. 103; PDF p. 116.
    TypeSpecifierRequired,
    /// Clang and clang-cl: a nonempty identifier list in a function
    /// declarator that is no definition, an error no option controls.
    /// C99: §6.7.5.3p3, p. 118; PDF p. 130.
    IdentifierListDeclaration,
    /// C99: §6.8.6.4p3, p. 139; PDF p. 151.
    InvalidReturnConversion,
    /// C99: §6.8.5p3, p. 135; PDF p. 147.
    InvalidForDeclaration,
    /// C99: §6.8.1p3, p. 132; PDF p. 144.
    DuplicateLabel,
    /// C99: §6.8.6.1p1, p. 137; PDF p. 149.
    UndefinedLabel,
    /// GNU extension: local labels have lexical scope, unlike the function
    /// scope in C99 §6.2.1p3, p. 29; PDF p. 41.
    /// GNU extension: GCC manual, "Local Labels".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Local-Labels.html>
    DuplicateLocalLabel,
    /// GNU extension: a local-label declaration requires a definition.
    /// C99 labels are implicit definitions: §6.2.1p3, p. 29; PDF p. 41.
    /// GNU extension: GCC manual, "Local Labels".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Local-Labels.html>
    UndefinedLocalLabel,
    /// GNU extension: GCC "Statement Exprs" forbids jumping into expressions.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Statement-Exprs.html>
    /// C99: §6.8.6.1p1, p. 137; PDF p. 149 (extended goto constraint).
    JumpIntoStatementExpression,
    /// GNU extension to switch dispatch, C99 §6.8.4.2p5, p. 134; PDF p. 146.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Statement-Exprs.html>
    SwitchIntoStatementExpression,
    /// C99: §6.8.6.1p1, p. 137; PDF p. 149.
    JumpIntoVariableScope,
    /// C99: §6.8.4.2p2, p. 134; PDF p. 146.
    SwitchIntoVariableScope,
    /// GNU extension: a computed goto may reach every address-taken label,
    /// so one inside a variably modified scope the goto is outside of is an
    /// error, as in Clang. C99: §6.8.6.1p1, p. 137; PDF p. 149.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Labels-as-Values.html>
    IndirectJumpIntoVariableScope,
    /// GNU extension: GCC "Statement Exprs" makes a computed goto into a
    /// statement expression undefined; Clang rejects a possible one.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Statement-Exprs.html>
    IndirectJumpIntoStatementExpression,
    /// GNU extension: a computed goto can only reach labels whose address
    /// is taken in its function, so without one it has no target; Clang
    /// rejects it. <https://gcc.gnu.org/onlinedocs/gcc/Labels-as-Values.html>
    IndirectGotoWithoutLabels,
    /// GNU extension: a computed goto's operand converts to `const void *`
    /// as by simple assignment. C99: §6.5.16.1p1, p. 92; PDF p. 104.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Labels-as-Values.html>
    InvalidComputedGoto,
    /// GNU extension: `&&label` names a label of the enclosing function, so
    /// it cannot appear outside a function body.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Labels-as-Values.html>
    LabelAddressOutsideFunction,
    /// A goto into a `__try`, `__except` or `__finally` block, in Clang's
    /// words. MSVC extension: Microsoft Learn, "Compiler Error C2705".
    JumpIntoSehBlock,
    /// Switch dispatch into one of those blocks.
    /// MSVC extension: Microsoft Learn, "Compiler Error C2705".
    SwitchIntoSehBlock,
    /// A computed goto into or out of one of those blocks, which Clang
    /// rejects. GNU extension: GCC manual, "Labels as Values".
    IndirectJumpSehBlock,
    /// A `goto`, `break`, `continue` or `return` that leaves a `__finally`
    /// block, which a termination handler running for an exception must
    /// not do; the name is what `cl` names: the label or the keyword.
    /// MSVC extension: Microsoft Learn, "try-finally statement"; "Compiler
    /// Warning (level 1) C4532".
    JumpOutOfFinally,
    /// `__leave` outside every `__try` block, in Clang's words.
    /// MSVC extension: Microsoft Learn, "try-except statement"; "Compiler
    /// Error C2703".
    LeaveOutsideTry,
    /// C99: §6.8.1p2, p. 131; PDF p. 143.
    CaseOutsideSwitch,
    /// C99: §6.8.4.2p3, p. 134; PDF p. 146.
    /// GNU extension: GCC manual, "Case Ranges".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Case-Ranges.html>
    EmptyCaseRange,
    /// C99: §6.8.6.3p1, p. 138; PDF p. 150.
    BreakOutsideLoopOrSwitch,
    /// C99: §6.8.6.2p1, p. 138; PDF p. 150.
    ContinueOutsideLoop,
    /// A C2y named `break` or `continue` whose name names no statement it
    /// may jump out of or continue; the diagnostic's name holds the
    /// message in the words of the compiler whose rules apply.
    /// C2y (N3355): §6.8.7.3p1, §6.8.7.4p1.
    NamedJump(NamedJumpFault),
    /// C99: §6.8.4.2p3, p. 134; PDF p. 146.
    DuplicateCase,

    /// C99: §6.7.7, p. 123-124; PDF p. 135-136.
    UnknownTypedef,
    /// C99: §6.5.1p2, p. 69; PDF p. 81.
    UndeclaredIdentifier,
    /// [`Self::UndeclaredIdentifier`] outside any function, which GCC words
    /// differently.
    UndeclaredOutsideFunction,
    /// Clang-compatible extension, `-Wpredefined-identifier-outside-function`;
    /// C99: §6.4.2.2p1, p. 52; PDF p. 64.
    PredefinedOutsideFunction,
    /// Clang-compatible extension; C99: §6.5.2.2p6,p9, pp. 71-72;
    /// PDF pp. 83-84; §7.1.4p2, p. 167; PDF p. 179.
    ImplicitLibraryFunction(StringCacheId),
    /// C99: §6.5.3.2p1, p. 78; PDF p. 90.
    InvalidAddressOperand,
    /// Intrinsic-only GNU builtins have no addressable external function.
    /// GNU extension: GCC manual, "Built-in Functions Provided by GCC".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Library-Builtins.html>
    BuiltinRequiresCall,
    /// A checked library builtin whose prototype names `FILE` before the
    /// program declares it, as Clang requires `<stdio.h>`.
    /// GNU extension: GCC "Object Size Checking"; C99: §7.19.1p2, p. 262;
    /// PDF p. 274.
    BuiltinRequiresHeader,
    /// GNU extension: GCC "Object Size Checking" mode constraint.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Object-Size-Checking.html>
    InvalidObjectSizeMode,
    /// GNU extension: GCC "Getting the Return or Frame Address of a Function"
    /// level constraint.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Return-Address.html>
    InvalidFrameLevel,
    /// GNU extension: GCC "Nonlocal Gotos": the second argument of
    /// `__builtin_longjmp` must be the constant 1.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Nonlocal-Gotos.html>
    InvalidLongjmpValue,
    /// GNU extension: an operand of `__builtin_clear_padding` that GCC or
    /// Clang refuses; the name holds that compiler's words, which semantic
    /// analysis put together with the types.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
    ClearPaddingOperand,
    /// GNU extension: an operand of `__builtin_call_with_static_chain` that
    /// GCC or Clang refuses, a first that is no call or a second that is no
    /// pointer; the name holds that compiler's words.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
    StaticChainOperand,
    /// GNU extension: the bound of `__builtin_alloca_with_align_and_max`
    /// must be a constant, as GCC 13 requires it ("third argument to
    /// function ... must be a constant integer").
    InvalidAllocaMaximum,
    /// Clang's `-Wconstant-conversion`: an implicit conversion changes an
    /// integer constant's value; the payload is the interned message.
    /// C99: §6.3.1.3p3, p. 43; PDF p. 55.
    ConstantConversion(StringCacheId),
    /// GCC's `-Woverflow`: a floating constant converted out of an integer
    /// type's range in a static initializer, which stores the saturated
    /// value; the payload is the interned message.
    /// C99: §6.3.1.4 paragraph 1, p. 43; PDF p. 55.
    FloatOverflow(StringCacheId),
    /// What GCC or Clang warns of an exceptional operation on integer
    /// constants, in its words, with the group that controls it.
    ExceptionalConstant(crate::configuration::DiagnosticGroup, StringCacheId),
    /// What only the compiler a personality stands in for refuses, in its
    /// words.
    CompilerRefusal(StringCacheId),
    /// What GCC warns of, unconditionally, where bcc otherwise refuses,
    /// in its words: an invalid constant argument that it replaces.
    CompilerWarning(StringCacheId),
    /// GCC's `-pedantic` report of a folded value where a constant
    /// expression is required, in its words.
    PedanticConstant(StringCacheId),
    /// Clang 23's report of syntax C2y adds used before C2y, in its words,
    /// under `-Wc2y-extensions`: `++` or `--` on a complex operand.
    C2yExtension(StringCacheId),
    /// GCC's pedantic "overflow in constant expression": a static
    /// initializer's floating value converted out of an integer type's
    /// range, by a cast too, or arithmetic on one.
    /// C99: §6.6 paragraph 4, p. 95; PDF p. 107.
    PedanticOverflow,
    /// Clang's `-Wliteral-conversion`: a floating literal's implicit
    /// conversion to an integer type is out of range or changes its value;
    /// the payload is the interned message.
    /// C99: §6.3.1.4 paragraph 1, p. 43; PDF p. 55.
    LiteralConversion(StringCacheId),
    /// A string literal initializes an array too short for its characters,
    /// null character aside; the characters that fit are stored. GCC and
    /// Clang accept it with a warning, as the constraint violation it is.
    /// C99: §6.7.8 paragraph 2, p. 125; PDF p. 137; paragraph 14, p. 126;
    /// PDF p. 138.
    ExcessString,
    /// GNU extension: GCC "Other Builtins" probability constraint.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
    InvalidBuiltinProbability,
    /// GNU extension: GCC "Other Builtins" alignment constraint.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
    InvalidBuiltinAlignment,
    /// GNU extension: GCC "Other Builtins" prefetch read/write constraint.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
    InvalidPrefetchReadWrite,
    /// GNU extension: GCC "Other Builtins" prefetch locality constraint.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
    InvalidPrefetchLocality,
    /// C99: §6.5.3p1, p. 78; PDF p. 90.
    InvalidUnaryOperand,
    /// C99: §6.5.16p2, p. 91; PDF p. 103.
    ExpectedModifiableLvalue,
    /// TCC's warning for a write through a const-qualified lvalue, which
    /// it carries out (the TCC identity only). Extension to C99 §6.5.16p2,
    /// p. 91; PDF p. 103.
    ReadOnlyLocation,
    /// C99: §6.5.2.1p1, p. 70; PDF p. 82.
    InvalidSubscript,
    /// C99: §6.5.5p2, p. 82; PDF p. 94.
    InvalidArithmeticOperands,
    /// C99: §6.5.6p2-3, pp. 82-83; PDF pp. 94-95.
    InvalidAdditiveOperands,
    /// C99: §6.5.7p2, p. 84; PDF p. 96.
    InvalidIntegerOperands,
    /// C99: §6.5.13p2, p. 89; PDF p. 101.
    InvalidLogicalOperands,
    /// C99: §6.5.8p2, p. 85; PDF p. 97.
    InvalidComparisonOperands,
    /// C99: §6.5.15p2-3, p. 90; PDF p. 102.
    InvalidConditionalOperands,
    /// C99: §6.5.16.1p1, p. 92; PDF p. 104.
    InvalidAssignment,
    /// C99: §6.5.4p2-4, p. 81; PDF p. 93.
    InvalidCast,
    /// C99: §6.5.3.4p1, p. 80; PDF p. 92.
    InvalidSizeof,
    /// An lvalue of incomplete structure, union or enumeration type used
    /// for its value. C99 leaves the behavior undefined; GCC and Clang
    /// reject it, and there is no value to load.
    /// C99: §6.3.2.1p2, p. 46; PDF p. 58.
    IncompleteValue,
    /// C99: §6.5.2.3p1-2, p. 72; PDF p. 84.
    InvalidMemberAccess,
    /// C99: §6.5.2.3p1-2, p. 72; PDF p. 84.
    IncompleteMemberAccess,
    /// C99: §6.3.2.2p1, p. 46; PDF p. 58.
    VoidValueUsed,
    /// C99: §6.5.2.2p1, p. 71; PDF p. 83.
    InvalidCall,
    /// C99: §6.5.2.2p2, p. 71; PDF p. 83.
    InvalidArgumentCount,
    /// C99: §6.5.2.2p2, p. 71; PDF p. 83.
    TooFewArguments,
    /// C99: §6.5.2.2p2, p. 71; PDF p. 83.
    TooManyArguments,
    /// C99: §6.5.2.2p2, p. 71; PDF p. 83.
    InvalidArgumentType,
    /// Clang: Microsoft's `selectany` applies to data with external linkage.
    /// MSVC extension: Microsoft Learn, "selectany".
    SelectAnySubject,
    /// Clang: Microsoft's `__annotation` takes wide string literals only.
    /// MSVC extension: Microsoft Learn, "__annotation".
    AnnotationArgument,
    /// `__builtin_cpu_supports` or `__builtin_cpu_is` of anything but a string
    /// literal. GCC manual, "x86 Built-in Functions".
    CpuBuiltinNotLiteral,
    /// GCC: a name `__builtin_cpu_supports` or `__builtin_cpu_is` doesn't know.
    CpuBuiltinParameter,
    /// Clang: a name `__builtin_cpu_is` doesn't know.
    CpuNameUnknown,
    /// Clang: a name `__builtin_cpu_supports` doesn't know, which it warns
    /// about and answers 0.
    CpuFeatureUnknown,
    /// Clang: a runtime processor query on a target without such processors.
    CpuBuiltinTarget,
    /// C99: §6.5.2.5p1, p. 75; PDF p. 87.
    InvalidCompoundLiteral,
    /// An array of register storage converted to a pointer, which GCC and
    /// Clang reject as taking the register object's address.
    /// C99: §6.3.2.1p3, p. 46; PDF p. 58.
    RegisterArrayAddress,
    /// Clang: a compound literal with a storage-class specifier, which C23
    /// allows but Clang 23 does not parse ("expected expression").
    /// C23 (N3220): §6.5.3.6 paragraph 4, p. 79; PDF p. 92.
    LiteralStorageClass,
    /// C99: §6.8.4.1p1, p. 133; PDF p. 145.
    InvalidCondition,
    /// C99: §6.8.4.2p1, p. 134; PDF p. 146.
    InvalidSwitchExpression,
    /// C11: §6.7.10p2-3, p. 145; PDF p. 163. C99 ICE evaluation:
    /// §6.6p6, p. 95; PDF p. 107.
    FailedAssertion,
    /// C99: §6.7.8p2-3, p. 125; PDF p. 137.
    InvalidInitializer,
    /// GCC: an automatic array initialized by an array compound literal;
    /// Clang: by one whose initializer has side effects.
    /// GNU extension: GCC manual, "Compound Literals".
    NonConstantArrayInitializer,
    /// C99: §6.7.8p2, p. 125; PDF p. 137.
    ExcessInitializer,
    /// An element beyond the object, which GCC and Clang warn about and drop.
    /// C99: §6.7.8p2, p. 125; PDF p. 137.
    ExcessElements(InitializedObject),
    /// Elements after a string in the braces of the array it initializes.
    /// C99: §6.7.8 paragraph 2, p. 125; PDF p. 137.
    ExcessCharArray,
    /// A flexible array member given elements outside a static object's own
    /// structure; GNU C allows only that case, and Clang an empty list too.
    /// C99: §6.7.2.1p16, p. 103; PDF p. 115; §6.7.8p2, p. 125; PDF p. 137.
    FlexibleArrayInitializer,
    /// A designator naming a flexible array member with an initializer that
    /// is neither a brace-enclosed list nor a string literal, an error in
    /// GCC and Clang. GNU extension: GCC manual, "Arrays of Length Zero".
    /// C99: §6.7.2.1p16, p. 103; PDF p. 115; §6.7.8p16, p. 126; PDF p. 138.
    FlexibleArrayBraces,
    /// A designator into an element of a flexible array member, which GCC
    /// and Clang reject. GNU extension: GCC manual, "Arrays of Length Zero".
    /// C99: §6.7.2.1p16, p. 103; PDF p. 115; §6.7.8p6-7, p. 125; PDF p. 137.
    FlexibleArrayDesignator,
    /// Clang's `-Winitializer-overrides`: a later initializer replaces all
    /// of a subobject an earlier one initialized.
    /// C99: §6.7.8p19, p. 127; PDF p. 139.
    InitializerOverride,
    /// Clang's `-Winitializer-overrides`: a later initializer replaces part
    /// of a subobject an earlier expression initialized as a whole.
    /// C99: §6.7.8p19, p. 127; PDF p. 139.
    PartialInitializerOverride,
    /// C99: §6.7.8p6-7, p. 125; PDF p. 137.
    InvalidDesignator,
    /// C99: §6.7.8p4, p. 125; PDF p. 137.
    NonConstantInitializer,
    /// C99: §6.9p2, p. 140; PDF p. 152.
    InvalidStorage,
    /// C99: §6.7.1p5, p. 98; PDF p. 110.
    InvalidFunctionStorage,
    /// C11: §6.7.1p4, p. 109; PDF p. 127.
    ThreadLocalFunction,
    /// C11: §6.7.1p3, p. 109; PDF p. 127.
    ThreadLocalBlockScope,
    /// C11: §6.7.1p3, p. 109; PDF p. 127.
    ThreadLocalAfterNonThreadLocal,
    /// C11: §6.7.1p3, p. 109; PDF p. 127.
    NonThreadLocalAfterThreadLocal,
    /// C99: §6.7.8p5, p. 125; PDF p. 137.
    LinkedBlockInitializer,
    /// C99: §6.7.3p2, p. 108; PDF p. 120.
    InvalidRestrict,
    /// C99: §6.7.3p8, p. 109; PDF p. 121. Qualifying a function type is
    /// undefined.
    QualifiedFunction,
    /// C99: §6.7.4p2-4, p. 112; PDF p. 124.
    InvalidInline,
    /// C99: §6.7.4p2, p. 112; PDF p. 124. A parameter declares an object.
    InlineParameter,
    /// C99: §6.7.5.2p1; 6.7.5.3p1, p. 116-118; PDF p. 128-130.
    InvalidDerivedType,
    /// C99: §6.7.5.2p1, p. 116; PDF p. 128.
    InvalidArrayBound,
    /// C99: §6.7.5.2p4, pp. 116-117; PDF pp. 128-129. Function definitions
    /// report `DefinitionStarArray` instead.
    InvalidStarBound,
    /// Implementation limit, C99: §5.2.4.1p1, pp. 20-21; PDF pp. 32-33;
    /// §6.5.6p9, pp. 83-84; PDF pp. 95-96.
    ObjectTooLarge,
    /// [`Self::ObjectTooLarge`] at Clang's limit, a size of at most 61 bits
    /// (`ConstantArrayType::getMaxSizeBits`), under its rules.
    ObjectTooLargeForClang,
    /// A variably modified member, which Clang never accepts.
    /// C99: §6.7.2.1 paragraph 8, p. 102; PDF p. 114; §6.7.5.2 paragraph 2,
    /// p. 116; PDF p. 128.
    VariableMember,
    /// C99: §6.7.5.2p2, p. 116; PDF p. 128; members §6.7.2.1p8, p. 102;
    /// PDF p. 114.
    FileScopeVariableType,
    /// C99: §6.7p4; 6.2.7p2, p. 97; 40; PDF p. 109; 52.
    IncompatibleDeclaration,
    /// A declaration of a Microsoft compiler intrinsic whose type is not
    /// the intrinsic's (Clang's `conflicting types for '__va_start'`).
    /// MSVC extension; C99: §6.2.7p2, p. 40; PDF p. 52.
    IncompatibleIntrinsicDeclaration,
    /// A function definition of a Microsoft compiler intrinsic (Clang's
    /// `definition of builtin function`). MSVC extension; C99: §6.9.1,
    /// pp. 141-142; PDF pp. 153-154.
    IntrinsicDefinition,
    /// C99: §6.7p3, p. 97; PDF p. 109.
    DuplicateDeclaration,
    /// [`Self::DuplicateDeclaration`] of a typedef name as another typedef
    /// of a different type, which TCC words apart. C99: §6.7p3, p. 97;
    /// PDF p. 109.
    TypedefRedeclaration,
    /// C99: §6.2.2p4-7, pp. 30-31; PDF pp. 42-43.
    ConflictingLinkage,
    /// C99: §6.7.2.3p2, p. 106; PDF p. 118.
    TagKindMismatch,
    /// C99: §6.7.2.3p1, p. 106; PDF p. 118.
    TagRedefinition,
    /// C99: §6.6p3-6, p. 95; PDF p. 107.
    InvalidConstant,
    /// C99: §6.6p4; 6.5p5, p. 95; 67; PDF p. 107; 79.
    ConstantOverflow,
    /// C99: §6.7.2.2p4, p. 105; PDF p. 117. Values outside int that share
    /// one 64-bit type are the policy extension of §6.7.2.2p2.
    EnumeratorRange,
    /// An enumeration's fixed underlying type is not an integer type, or is
    /// an enumeration, a bit-precise type, or (under Clang's rules) atomic.
    /// C23 (N3220): §6.7.3.3 paragraph 5, p. 109; PDF p. 122.
    InvalidEnumUnderlyingType,
    /// Two declarations of an enumeration give incompatible fixed
    /// underlying types.
    /// C23 (N3220): §6.7.3.3 paragraph 7, p. 110; PDF p. 123.
    EnumUnderlyingMismatch,
    /// An enumeration is declared both with and without a fixed underlying
    /// type.
    /// C23 (N3220): §6.7.3.3 paragraph 8, p. 110; PDF p. 123.
    EnumFixedMismatch,
    /// `enum E : T` that neither defines the enumeration nor is the whole
    /// declaration `enum E : T;`.
    /// C23 (N3220): §6.7.3.3 paragraph 6, p. 110; PDF p. 123.
    MisplacedEnumUnderlyingType,
    /// An enumerator of an enumeration with a fixed underlying type whose
    /// value that type does not hold; an implicit one past its maximum is
    /// an overflow.
    /// C23 (N3220): §6.7.3.3 paragraph 3, p. 109; PDF p. 122.
    EnumeratorUnderlyingRange {
        implicit: bool,
    },
    /// Clang: a reference, inside the list of an enumeration defined again,
    /// to an enumeration constant that list declares again finds both
    /// declarations.
    /// C23 (N3220): §6.7.3.3 paragraph 14, p. 111; PDF p. 124.
    AmbiguousEnumerator,
    /// C99: §6.7.2.1p2, p. 101; PDF p. 113.
    InvalidMember,
    /// C99: §6.7p3; 6.2.3p1, p. 97; 31; PDF p. 109; 43.
    DuplicateMember,
    /// C99: §6.7.2.1p4, p. 101; PDF p. 113.
    InvalidBitFieldType,
    /// C99: §6.7.2.1p3, p. 101; PDF p. 113.
    InvalidBitFieldWidth,
    /// C99: §6.7.2.1p3, p. 101; PDF p. 113.
    NamedZeroWidthBitField,
    /// `typeof` of an expression that designates a bit-field member, which
    /// Clang and GCC refuse in every language mode.
    /// C23 (N3220): §6.7.3.6 paragraph 3, p. 117; PDF p. 130.
    TypeofBitField,
    /// A statement expression outside a function body (at file scope, or in
    /// a function definition's parameters), which Clang and GCC refuse
    /// without reading its body.
    /// GNU extension: GCC manual, "Statement Exprs".
    FileScopeStatementExpression,
    /// GCC: a `_BitInt` width that is zero or negative; Clang: an
    /// `unsigned _BitInt` width below 1.
    /// C23: §6.7.3.1 paragraph 4, p. 104; PDF p. 117.
    NonPositiveBitIntWidth,
    /// A signed `_BitInt` width below 2.
    /// C23: §6.7.3.1 paragraph 4, p. 104; PDF p. 117.
    SignedBitIntWidth,
    /// A `_BitInt` width above `BITINT_MAXWIDTH`.
    /// C23: §6.7.3.1 paragraph 4, p. 104; PDF p. 117.
    BitIntWidthTooLarge,
    /// C99: §6.7.5.2p1; §6.7.5.3p2 and p10, pp. 116-119; PDF pp. 128-131.
    InvalidParameter,
    /// C99: §6.7p7, p. 98; PDF p. 110.
    IncompleteObject,
    /// C11: §6.7.2.4p3, p. 121; PDF p. 139; §6.7.3p3.
    InvalidAtomicType,
    /// C11: §6.5.1.1p2, p. 79; PDF p. 97.
    InvalidGenericSelection,
    /// Clang/GCC type-generic atomic builtin constraints.
    /// Clang extension: Clang Language Extensions, "C11 atomic builtins".
    /// <https://clang.llvm.org/docs/LanguageExtensions.html#c11-atomic-builtins>
    /// GNU extension: GCC manual, "__atomic Builtins".
    /// <https://gcc.gnu.org/onlinedocs/gcc/_005f_005fatomic-Builtins.html>
    /// GNU extension: GCC manual, "__sync Builtins".
    /// <https://gcc.gnu.org/onlinedocs/gcc/_005f_005fsync-Builtins.html>
    InvalidAtomicOperand,
    /// Clang: an `__atomic` builtin other than `__atomic_test_and_set` and
    /// `__atomic_clear` on a `_BitInt` object, which GCC accepts.
    /// Clang extension: the error "argument to atomic builtin of type
    /// '`_BitInt`' is not supported".
    AtomicBuiltinBitInt,
    /// Clang: a `__sync` builtin on a `_BitInt` whose width is not a power
    /// of two, which GCC accepts.
    /// Clang extension: the error "atomic memory operand must have a
    /// power-of-two size".
    AtomicOperandSize,
    /// Clang: a `__sync` builtin on an object of more than 16 bytes, as a
    /// `_BitInt` above 128 bits is; GCC refuses it too ("operand type ...
    /// is incompatible").
    /// Clang extension: the error "address argument to atomic builtin must
    /// be a pointer to 1,2,4,8 or 16 byte type".
    AtomicOperandBytes,
    /// Clang: `__builtin_mul_overflow` with a signed `_BitInt` operand or
    /// result of more than 128 bits, which GCC accepts.
    /// Clang extension: the error "`__builtin_mul_overflow` does not support
    /// 'signed `_BitInt`' operands of more than 128 bits".
    OverflowBuiltinBitInt,
    /// An operand of `__builtin_add_overflow`, `__builtin_sub_overflow` or
    /// `__builtin_mul_overflow` that is not an integer. Under Clang's rules,
    /// a call written by C23's `ckd_add`, `ckd_sub` or `ckd_mul` also may
    /// not take a plain `char`, `bool`, bit-precise or enumerated operand.
    /// The name holds the words of the compiler whose format is in use.
    /// GNU extension: GCC "Integer Overflow Builtins". C23: §7.20.1p3,
    /// p. 313; PDF p. 326.
    OverflowBuiltinOperand,
    /// A pointer operand of a generic `__atomic` builtin that GCC refuses:
    /// no pointer, a pointer to a function or to a variably modified type,
    /// or one to an object of another size than the first operand's. The
    /// name holds GCC's words.
    /// GNU extension: GCC manual, "__atomic Builtins".
    AtomicGenericOperand,
    /// The third argument of one of those builtins that does not point to
    /// a modifiable integer. Under the rules above, `ckd_*` also refuses
    /// the same types as for an operand.
    OverflowBuiltinResult,
    /// A type-generic bit builtin's operand that is no integer: GCC's
    /// "does not have integral type", Clang's "must be a scalar unsigned
    /// integer type".
    /// GNU extension: GCC manual, "Bit Operation Builtins".
    BitBuiltinNotInteger,
    /// A signed operand of a type-generic bit builtin that counts an
    /// unsigned one's bits: GCC's "has signed type", Clang's "must be a
    /// scalar unsigned integer type".
    /// GNU extension: GCC manual, "Bit Operation Builtins".
    BitBuiltinSigned,
    /// An unsigned operand of GCC's `__builtin_ffsg` or `__builtin_clrsbg`,
    /// which take a signed one: GCC's "has unsigned type".
    /// GNU extension: GCC manual, "Bit Operation Builtins".
    BitBuiltinUnsigned,
    /// A `bool` or enumerated operand, which GCC refuses for every
    /// type-generic bit builtin and Clang for the `__builtin_stdc_*` forms
    /// other than the rotations.
    /// GNU extension: GCC manual, "Bit Operation Builtins".
    BitBuiltinBoolOrEnum,
    /// The result for zero given to `__builtin_clzg` or `__builtin_ctzg`
    /// whose promoted type is not `int`.
    /// GNU extension: GCC manual, "Bit Operation Builtins".
    BitBuiltinFallback,
    /// A rotation count that is no integer, or under GCC's rules an
    /// enumerated one.
    /// GNU extension: GCC manual, "Bit Operation Builtins".
    BitBuiltinRotateCount,
    /// Clang diagnoses invalid constant orders as warnings.
    /// GNU extension: GCC manual, "__atomic Builtins".
    /// <https://gcc.gnu.org/onlinedocs/gcc/_005f_005fatomic-Builtins.html>
    InvalidAtomicOrder,
    /// Compare-exchange failure order cannot release.
    /// GNU extension: GCC manual, "__atomic Builtins".
    /// <https://gcc.gnu.org/onlinedocs/gcc/_005f_005fatomic-Builtins.html>
    /// C11: §7.17.7.4 paragraph 2, p. 283; PDF p. 301.
    InvalidAtomicFailureOrder,
    /// GCC Additional Floating Types, target availability.
    /// GNU extension: GCC manual, "Floating Types".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Floating-Types.html>
    UnsupportedFloat128,
    /// No decimal floating types: bcc provides them as GCC does, in the BID
    /// encoding, under the GCC identity on the x86-64 Linux targets; Clang
    /// has none on x86-64.
    /// C23: §6.2.5 paragraph 13, p. 39; PDF p. 52 (the types are
    /// conditional: `__STDC_IEC_60559_DFP__`, §6.10.10.4).
    UnsupportedDecimal,
    /// A decimal floating operand meets a standard floating, complex or
    /// vector operand.
    /// C23: §6.3.1.8 paragraph 1, pp. 48-49; PDF pp. 61-62.
    MixedDecimalOperands(MixedDecimal),
    /// `_Float128` needs binary128 and `_Float64x` a format wider than
    /// binary64, which the target lacks.
    /// C23: implementation-defined extended types, §H.2.4 paragraph 2,
    /// p. 554; PDF p. 567.
    UnsupportedInterchangeFloat,
    /// `_Float16` on a target whose ABI has no binary16 type: the pinned
    /// Clang rejects it on WebAssembly.
    /// C23: implementation-defined interchange types, §H.2.2 paragraph 1,
    /// p. 553; PDF p. 566.
    UnsupportedFloat16,
    /// `__bf16` on a target whose ABI has no bfloat16 type: the pinned Clang
    /// rejects it on WebAssembly.
    /// Clang Language Extensions, "Half-Precision Floating Point".
    UnsupportedBFloat16,
    /// `_Complex __bf16`: neither GCC nor Clang has the complex type.
    /// Extension to C99 §6.7.2 paragraph 2, pp. 99-100; PDF pp. 111-112.
    ComplexBFloat16,
    /// `_Complex __fp16`: Clang has no complex storage type.
    /// Extension to C99 §6.7.2 paragraph 2, pp. 99-100; PDF pp. 111-112.
    ComplexFp16,
    /// A parameter of type `__fp16`, which Clang refuses: the type is
    /// storage only.
    /// Clang Language Extensions, "Half-Precision Floating Point".
    Fp16Parameter,
    /// A function returning `__fp16`, which Clang refuses.
    /// Clang Language Extensions, "Half-Precision Floating Point".
    Fp16Return,
    /// GCC Other Builtins: `choose_expr` requires an integer constant.
    /// GNU extension: GCC manual, "Other Builtins".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
    InvalidChooseCondition,
    /// Clang extension: a selected `diagnose_if` or `unavailable` contract.
    /// <https://clang.llvm.org/docs/AttributeReference.html#diagnose-if>
    CallAttribute,
    /// GNU function `warning` attribute on an emitted direct call.
    CallAttributeWarning,
    /// GCC's and Clang's `-Wpsabi`: a vector of 32 or 64 bytes travels
    /// without the feature that changes how it travels, in words lowering
    /// puts together (`lowering/psabi.rs`).
    PsAbi,
    /// A use of a declaration marked `deprecated`, whose words semantic
    /// analysis puts together (`attributes/availability.rs`).
    /// C23: §6.7.13.5p6, p. 146; PDF p. 159.
    Deprecated,
    /// A use of a declaration marked `unavailable`, an error in GCC and
    /// Clang. GNU extension: GCC manual, "Common Function Attributes".
    Unavailable,
    /// A discarded call to a function or of a type marked `nodiscard` or
    /// `warn_unused_result`, in the group named, whose words semantic
    /// analysis puts together (`attributes/discard.rs`).
    /// C23: §6.7.13.3p4, p. 144; PDF p. 157.
    DiscardedResult(crate::configuration::DiagnosticGroup),
    /// A `nodiscard` or `warn_unused_result` on a function that returns
    /// nothing, ignored, in the group and words of the compiler.
    IgnoredDiscard(crate::configuration::DiagnosticGroup),
    /// Clang extension: overload candidates require viable conversions and
    /// satisfied `enable_if` predicates.
    /// <https://clang.llvm.org/docs/AttributeReference.html#overloadable>
    NoViableOverload,
    /// Clang extension: overload selection requires a unique best candidate.
    /// <https://clang.llvm.org/docs/AttributeReference.html#overloadable>
    AmbiguousOverload,
    /// GCC Vector Extensions and Clang Vectors and Extended Vectors.
    /// GNU extension: GCC manual, "Vector Extensions".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Vector-Extensions.html>
    /// Clang extension: Clang Language Extensions, "Vectors and Extended
    /// Vectors".
    /// <https://clang.llvm.org/docs/LanguageExtensions.html#vectors-and-extended-vectors>
    InvalidVectorAttribute,
    /// [`Self::InvalidVectorAttribute`] for an element type GCC's vectors
    /// do not take, which GCC words apart ("invalid vector type for
    /// attribute `vector_size`").
    InvalidVectorElement,
    InvalidAlignmentAttribute,
    InvalidStandardAlignment,
    /// An alignment request above the 2^28 bytes GCC accepts, under GCC's
    /// rules; Clang's ignore it. GNU extension: GCC manual, "Common
    /// Variable Attributes", aligned.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Variable-Attributes.html>
    ExcessiveAlignment,
    /// A typedef of a structure or union type that names another scalar
    /// storage order than the record's own. GCC makes a variant of the type
    /// with that order, which bcc's nominal record types do not have, and
    /// ignoring the attribute would store the scalars in the other order
    /// than GCC's. GNU extension: GCC manual, "Common Type Attributes",
    /// `scalar_storage_order`.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
    UnsupportedScalarStorageOrder,
    /// A `gcc_struct` record on an MSVC target under Clang's rules: Clang
    /// 23 has no System V record layout for the Microsoft ABI and rejects
    /// the record when its layout is needed; bcc rejects its definition.
    /// GNU extension: GCC manual, "x86 Type Attributes", `gcc_struct`.
    /// <https://gcc.gnu.org/onlinedocs/gcc/x86-Type-Attributes.html>
    ItaniumLayoutOnMicrosoftAbi,
    /// GCC's `scalar_storage_order` without exactly one argument.
    StorageOrderArgumentCount,
    /// GCC's `scalar_storage_order` with an argument other than the string
    /// `"big-endian"` or `"little-endian"`.
    StorageOrderArgument,
    /// `&` of a scalar that GCC's `scalar_storage_order` stores in the
    /// byte order opposite the target's: a pointer to it would read it in
    /// the target's order. GNU extension: GCC manual, "Common Type
    /// Attributes", `scalar_storage_order`.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
    ReverseStorageAddress,
    /// GCC's `-Wscalar-storage-order` for the address of an array in
    /// reverse storage order, taken by `&` or by array decay.
    ReverseStorageArrayAddress,
    /// An access to an atomic scalar in reverse storage order, which GCC
    /// refuses because the access takes the scalar's address.
    ReverseStorageAtomic,
    /// An access to an x87 extended scalar in reverse storage order, which
    /// GCC does not implement ("reverse storage order for `XFmode`").
    ReverseStorageExtended,
    /// `__typeof__` or `__auto_type` of an expression whose GCC type is an
    /// array in reverse storage order or a pointer to one; a bcc type does
    /// not carry the order (`expressions/storage_order.rs`).
    ReverseStorageType,
    /// A read or write of a scalar through a pointer into an array in
    /// reverse storage order whose order GCC decides by folding the
    /// pointer's expression, in forms bcc does not model
    /// (`expressions/storage_order.rs`).
    ReverseStorageFold,
    /// GCC's `-Wscalar-storage-order` for a union member whose structure or
    /// union type has another storage order than the union.
    StorageOrderPunning,
    /// GCC's `-Wscalar-storage-order` for a pointer conversion between
    /// pointed-to types of different storage orders.
    StorageOrderConversion,
    /// A `#pragma STDC FENV_ACCESS` neither at file scope nor before the
    /// first item of a compound statement, which Clang refuses.
    /// C99: §7.6.1 paragraph 2, p. 187; PDF p. 199.
    MisplacedFenvAccess,
    /// A `#pragma STDC FENV_ROUND` after the first item of a compound
    /// statement or inside an external declaration, which Clang refuses.
    /// C23 (N3220): §7.6.2 paragraph 2, p. 213; PDF p. 226.
    MisplacedFenvRound,
    /// A constant evaluated during translation in a constant rounding mode
    /// other than to nearest, which rounds a value bcc computes only to
    /// nearest: a `__float128`, `_Float16` or `__bf16` value, or an integer
    /// wider than 64 bits converted to a floating type. bcc refuses it
    /// rather than fold it in the wrong mode.
    /// C23 (N3220): §7.6.2 paragraph 4, p. 213; PDF p. 226.
    FenvRoundUnmodelled,
    InvalidModeAttribute,
    /// GNU `mode` on an enumeration whose values its width does not hold.
    /// GNU extension: GCC manual, "Common Type Attributes", `mode`.
    EnumModeTooSmall,
    /// An enumerator of a GNU `mode(TI)` enumeration above the signed
    /// 128-bit range, which GCC's unsigned 128-bit type holds and bcc's
    /// enumeration ranges do not: refused by name.
    /// GNU extension: GCC manual, "Common Type Attributes", `mode`.
    EnumeratorBeyondInt128,
    /// A `transparent_union` attribute ignored, as Clang warns: it names no
    /// union definition, or the union has no member, a floating or vector
    /// first member, or a member whose size differs from the first's or
    /// whose alignment exceeds it.
    /// GNU extension: GCC manual, "Common Type Attributes".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
    IgnoredTransparentUnion,
    /// An alignment specifier in a declaration that declares only a tag,
    /// which aligns nothing; the name is its keyword as Clang spells it.
    /// Clang's `-Wignored-attributes` controls it.
    /// C11: §6.7.5 paragraph 2, p. 127; PDF p. 145.
    UselessAlignment,
    /// [`Self::UselessAlignment`] as GCC reports it, which no option
    /// controls.
    UselessGccAlignment,
    /// `transparent_union` written on a declaration of something other than
    /// a union type: an object, function, parameter, member, structure or
    /// non-union typedef, which Clang ignores with a warning.
    /// GNU extension: GCC manual, "Common Type Attributes".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
    TransparentUnionNotUnion,
    /// `transparent_union` on a union specifier that does not define the
    /// union, which Clang ignores with a warning.
    /// GNU extension: GCC manual, "Common Type Attributes".
    TransparentUnionNotDefinition,
    /// `transparent_union` in the specifiers of a declaration that declares
    /// only a tag of this kind, outside the tag's specifier, which Clang
    /// ignores with a warning that the attribute belongs after the keyword.
    /// GNU extension: GCC manual, "Attribute Syntax".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Attribute-Syntax.html>
    TransparentUnionPlacement(super::types::TagKind),
    /// GCC Vector Extensions: compatible lanes and safe scalar splats.
    /// GNU extension: GCC manual, "Vector Extensions".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Vector-Extensions.html>
    InvalidVectorOperand,
    /// Clang Language Extensions: shuffle and conversion builtin contracts.
    /// Clang extension: Clang Language Extensions, "Builtin Functions".
    /// <https://clang.llvm.org/docs/LanguageExtensions.html#builtin-functions>
    InvalidVectorBuiltin,
    /// Clang x86 intrinsic immediate argument constraint.
    /// GNU extension: GCC manual, "x86 Built-in Functions".
    /// <https://gcc.gnu.org/onlinedocs/gcc/x86-Built-in-Functions.html>
    InvalidImmediate,
    /// Clang `-Wargument-outside-range`, an error by default: an x86
    /// builtin's immediate constant outside its range.
    /// Clang extension: Clang Language Extensions, "Builtin Functions".
    ImmediateOutOfRange {
        value: i64,
        low:   i32,
        high:  i32,
    },
    /// Clang's words for a gather's or scatter's scale outside 1, 2, 4
    /// and 8.
    /// Clang extension: Clang Language Extensions, "Builtin Functions".
    ScaleImmediate,
    /// Clang's words for an embedded-rounding operand other than
    /// `_MM_FROUND_CUR_DIRECTION` (4) or a direction with
    /// `_MM_FROUND_NO_EXC` (8 to 11).
    /// Clang extension: Clang Language Extensions, "Builtin Functions".
    RoundingImmediate,
    /// GCC's words for an x86 builtin's immediate outside the limits GCC
    /// checks when it expands the call (`builtins/x86_gcc_immediates.rs`).
    /// GNU extension: GCC manual, "x86 Built-in Functions".
    GccImmediate(&'static str),
    /// GNU extension: GCC manual, "Extended Asm"; C99 §J.5.10, p. 514;
    /// PDF p. 526.
    InvalidAsm(super::assembly::AsmFault),
    /// C23 `auto` and GNU `__auto_type` inference constraints, with each
    /// compiler's choices for the implementation-defined forms.
    /// C23 (N3220): §6.7.10 paragraphs 1-2, pp. 134-135; PDF pp. 147-148;
    /// §6.7.1 paragraph 12, p. 98; PDF p. 111.
    InvalidInference(super::inference::InferenceFault),
    /// C23 `constexpr` object and compound literal constraints.
    /// C23 (N3220): §6.7.2 paragraphs 2-6, p. 99; PDF p. 112.
    InvalidConstexpr(ConstexprFault),
    /// GCC's `hardbool` attribute misapplied, or an operation on a value
    /// of a hardbool type that bcc refuses. GNU extension: GCC manual,
    /// "Common Type Attributes", `hardbool`.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
    Hardbool(HardboolFault),
    /// The rules of x86 `interrupt` and `no_caller_saved_registers`, in each
    /// compiler's words.
    /// GNU extension: GCC manual, "x86 Function Attributes".
    InvalidMachineEntry(MachineEntryFault),
    /// Clang `-Wexcessive-regsave`: a handler or a function with
    /// `no_caller_saved_registers` calls a function without that attribute,
    /// so it saves every register the callee may change; `true` for a
    /// handler.
    /// Clang extension: Clang Attributes Reference, "interrupt (X86)".
    ExcessiveRegsave(bool),
    /// Clang `-Wunknown-attributes`: an attribute name no rule knows.
    /// C23: §6.7.13.2p2, p. 143; PDF p. 156 (unrecognized attributes are
    /// ignored). GNU extension: GCC manual, "Attribute Syntax".
    UnknownAttribute,
    /// [`Self::UnknownAttribute`] on a statement under GCC's identity, which
    /// GCC 14 words by the attribute's name alone, as every attribute it
    /// leaves on a statement (`c_warn_unused_attributes` in `c-parser.cc`).
    UnknownStatementAttribute,
    /// Clang `-Wignored-attributes`: an attribute that does not apply to
    /// this declaration, or whose effect bcc drops.
    /// Clang extension: Clang Attributes Reference.
    IgnoredAttribute,
    /// Clang `-Wignored-attributes`: a calling convention the target does
    /// not support (`catalog::unsupported_convention`), which Clang ignores;
    /// the name is the attribute as written, with its namespace.
    IgnoredConvention,
    /// Clang `-Wignored-attributes`: a declaration's attribute written in a
    /// type name, which declares nothing (`device_kernel` in a cast).
    IgnoredParsingType,
    /// Clang: an attribute's arguments have the wrong number or kind.
    /// GNU extension: GCC manual, "Attribute Syntax".
    AttributeArguments,
    /// Clang: an attribute argument must be an integer constant.
    /// C99: §6.6p6, p. 95; PDF p. 107.
    AttributeRequiresConstant,
    /// GCC: constructor and destructor priorities are 0 to 65535.
    /// GNU extension: GCC manual, "Common Function Attributes".
    InvalidPriority,
    /// GCC `-Wprio-ctor-dtor`: priorities 0 to 100 are reserved.
    /// GNU extension: GCC manual, "Common Function Attributes".
    ReservedPriority,
    /// Clang: `alias` and `section` apply to functions and global variables.
    /// GNU extension: GCC manual, "Common Variable Attributes".
    AttributeSubject,
    /// A `target` attribute's text that one compiler ignores, in its words
    /// (the diagnostic's name): Clang's `-Wignored-attributes` warning for a
    /// part it does not know, or GCC's `-Wattributes` one for an empty text,
    /// under the group it carries.
    /// GNU extension: GCC manual, "x86 Function Attributes", `target`.
    /// Clang extension: Clang Attributes Reference, "target".
    TargetAttribute(crate::configuration::DiagnosticGroup),
    /// A warning about an attribute in its compiler's words (the
    /// diagnostic's name), under that compiler's group: what an argument or
    /// a combination of attributes means to GCC or Clang.
    AttributeWarning(crate::configuration::DiagnosticGroup),
    /// GCC's "ignoring attribute 'X' because it conflicts with attribute
    /// 'Y'" (`-Wattributes`), for the attributes `noreturn` excludes
    /// (`emission/noreturn/gcc_order.rs`): its group's severity holds
    /// against global `-Werror`, as in GCC.
    GccAttributeConflict,
    /// An attribute's argument or combination its compiler refuses, in its
    /// words (the diagnostic's name).
    AttributeError,
    /// A `target` attribute one compiler refuses, in its words (the
    /// diagnostic's name), as GCC refuses a part it does not know.
    /// GNU extension: GCC manual, "x86 Function Attributes", `target`.
    InvalidTargetAttribute,
    /// GCC's `copy` where bcc does not give what GCC 14's gives
    /// (`attributes/copy.rs`); the name is the message.
    UnsupportedCopy,
    /// A function redeclared with another calling convention or `regparm`
    /// than its earlier declaration, in Clang's words.
    ConventionMismatch,
    /// Clang's warning about a cast of a function of the default calling
    /// convention to a pointer to a function of another, in its words.
    CastCallingConvention,
    /// A calling convention on a declarator whose type has no function
    /// type for it, in the compiler's words (the diagnostic's name).
    ConventionOnObject,
    /// Clang's refusal of a declaration of a function its `target`
    /// attribute multiversions, in its words (the diagnostic's name), with
    /// the note its other place carries.
    /// Clang extension: Clang Attributes Reference, "target".
    Multiversion(VersionNote),
    /// A GNU `alloc_size` attribute one compiler ignores, in its words (the
    /// diagnostic's name), under the group it carries: GCC's `-Wattributes`
    /// for a function that does not return a pointer or an operand that
    /// names no integer parameter, Clang's `-Wignored-attributes` for the
    /// return type.
    /// GNU extension: GCC manual, "Common Function Attributes", `alloc_size`.
    AllocSizeAttribute(crate::configuration::DiagnosticGroup),
    /// A GNU `alloc_size` attribute one compiler refuses, in its words:
    /// GCC's operand count, Clang's operands out of range, not constant, or
    /// naming a parameter that is not an integer.
    InvalidAllocSizeAttribute,
    /// Clang: a weak declaration needs external linkage.
    /// GNU extension: GCC manual, "Common Function Attributes", weak.
    WeakInternal,
    /// Clang: a definition cannot also be an alias.
    /// GNU extension: GCC manual, "Common Function Attributes", alias.
    AliasDefinition,
    /// Clang: an alias names a definition of this translation unit.
    /// GNU extension: GCC manual, "Common Function Attributes", alias.
    AliasTarget,
    /// Clang: an `ifunc` names a function definition of this translation
    /// unit, which another `ifunc` is not.
    /// GNU extension: GCC manual, "Common Function Attributes", ifunc.
    IfuncTarget,
    /// Clang: a function aliases a function and a variable a variable.
    AliasKind,
    /// An `ifunc` resolver that returns no pointer.
    IfuncResolver,
    /// A `weakref` on a declaration with external linkage.
    WeakrefLinkage,
    /// A bare `weakref` with no `alias` to name its target, under Clang.
    WeakrefAlias,
    /// GCC: a bare `weakref` with no `alias` anywhere, which GCC ignores
    /// with a warning.
    WeakrefWithoutAlias,
    /// GCC: `weak` or a bare `weakref` on a non-`static` redeclaration of
    /// an entity an earlier `static` declaration gave internal linkage.
    WeakAfterStatic,
    /// Clang: aliases that name each other in a cycle.
    AliasCycle,
    /// Clang `-Wattribute-alias`: alias and target have different types.
    AliasTypeMismatch,
    /// Clang `-Wsection`: a redeclaration names another section.
    SectionMismatch,
    /// GNU section extension: ELF NOBITS cannot contain function code.
    BssFunction,
    /// GNU section extension: ELF NOBITS cannot contain initialized bytes.
    BssInitializer,
    /// GNU section extension: ELF NOBITS cannot contain address fixups.
    BssFixups,
    /// Clang `-Wignored-attributes`: an unsupported visibility argument.
    InvalidVisibility,
    /// Clang: the cleanup argument names no function.
    /// GNU extension: GCC manual, "Common Variable Attributes", cleanup.
    CleanupNotFunction,
    /// Clang: cleanup names one function, not an overload set.
    CleanupOverloadSet,
    /// Clang: the cleanup function takes exactly one parameter.
    CleanupParameterCount,
    /// Clang: a pointer to the variable converts to the cleanup function's
    /// parameter type. C99: §6.5.16.1p1, p. 92; PDF p. 104.
    CleanupParameterType,
    /// Clang: a goto cannot bypass a cleanup variable's declaration.
    /// C99: §6.8.6.1p1, p. 137; PDF p. 149 (extended to cleanup scopes).
    JumpIntoCleanupScope,
    /// Clang: switch dispatch cannot bypass a cleanup variable's
    /// declaration. C99: §6.8.4.2p2, p. 134; PDF p. 146 (extended).
    SwitchIntoCleanupScope,
    /// Clang: an indirect goto cannot enter or leave a cleanup variable's
    /// scope. GNU extension: GCC manual, "Labels as Values".
    IndirectJumpCleanupScope,
    /// Clang `-Wignored-attributes`: an attribute a redeclaration adds after
    /// the entity's definition is ignored.
    /// Clang extension: Clang `SemaDecl.cpp`, `checkNewAttributesAfterDef`.
    AttributeAfterDefinition,
    /// Clang `-Winvalid-unevaluated-string`: an attribute's string names
    /// text, so an encoding prefix has no effect.
    /// C23: §6.4.5p1, p. 67; PDF p. 80 (encoding prefixes).
    UnevaluatedStringPrefix,
    /// Clang `-Wignored-attributes`: `__declspec` takes only the names
    /// Clang lists in that spelling, without GNU underscore wrapping.
    /// MSVC extension: Microsoft Learn, "`__declspec`".
    UnsupportedDeclspec,
    /// Clang `-Wignored-attributes`: MinGW does not import an inline
    /// function. MSVC extension: Microsoft Learn, "dllexport, dllimport".
    DllImportOnInline,
    /// Clang `-Wignored-attributes`: on MinGW, an inline redeclaration
    /// drops an earlier `dllimport`.
    DllImportRedeclaredInline,
    /// Clang `-Wdll-attribute-on-redeclaration`: a redeclaration adds
    /// `dllimport` or `dllexport` to an entity declared without it.
    DllAttributeOnRedeclaration,
    /// Clang: once a variable is used, or a function is used and the new
    /// attribute is `dllexport`, a redeclaration cannot add DLL storage.
    DllAttributeAfterUse,
    /// Clang `-Winconsistent-dllimport`: a redeclaration without
    /// `dllimport` drops the earlier one.
    DllImportDropped,
    /// Clang `-Winconsistent-dllimport`: on the Microsoft ABI, a definition
    /// without `dllimport` after an imported declaration is exported.
    DllExportAdded,
    /// Clang: DLL storage needs external linkage.
    DllInternal,
    /// Clang: thread-local data crosses no DLL boundary.
    DllThreadLocal,
    /// Clang: an imported function has only inline definitions here.
    DllImportFunctionDefinition,
    /// Clang: imported data is defined in another image.
    DllImportDataDefinition,
    /// Clang: an exported symbol cannot be hidden.
    DllExportHidden,
    /// Clang: an imported symbol has default visibility.
    DllImportVisibility,
    /// Clang: no declaration answered a `#pragma weak` name.
    /// GNU extension: GCC manual, "Weak Pragmas".
    WeakUndeclared,
    /// Clang: a use of a name `#pragma weak NAME = TARGET` declared again
    /// where it was declared already, which finds both declarations.
    /// GNU extension: GCC manual, "Weak Pragmas".
    AmbiguousWeakAlias,
    /// Clang: a string literal fills a character array but for its null
    /// character, which the array drops; the message, with the sizes, is
    /// the name.
    /// C99: §6.7.8p14, p. 126; PDF p. 138.
    UnterminatedString,
    /// Clang's `-Wc++-unterminated-string-initialization` (in `-Wc++-compat`):
    /// a string literal fills a character array but its null character,
    /// which C++ refuses, whether or not `nonstring` is written; the
    /// diagnostic's name is Clang's message.
    /// Clang: `CheckStringInit` in `clang/lib/Sema/SemaInit.cpp`.
    CxxUnterminatedString,
    /// GNU `nonstring` where Clang does not apply it, in Clang's words (the
    /// diagnostic's name): a `-Wignored-attributes` warning (with its group)
    /// for a declaration of no character array type or for a standard
    /// attribute after an array declarator, and an error (without one) for
    /// a standard attribute after a declaration specifier.
    /// Clang: `handleNonStringAttr` and `ProcessDeclAttributeList` in
    /// `clang/lib/Sema/SemaDeclAttr.cpp`.
    NonstringPlacement(Option<crate::configuration::DiagnosticGroup>),
    /// Under Clang's rules, an attribute of a standard list in a type
    /// position that Clang applies to no type, in Clang's words (the
    /// diagnostic's name): a `-Wignored-attributes` warning (with its group)
    /// for a `gnu::` attribute after a declarator, and an error (without
    /// one) otherwise. The spelling is the attribute's, which the note
    /// names.
    /// Clang: `processTypeAttrs` in `clang/lib/Sema/SemaType.cpp`.
    TypePositionAttribute(Option<crate::configuration::DiagnosticGroup>, StringCacheId),
}

impl SemanticErrorKind {
    /// Attribute-name policy warnings use Clang's independent suppression
    /// and severity groups. C99: §5.1.1.3p1, p. 11; PDF p. 23.
    pub(crate) const fn attribute_group(self) -> Option<crate::configuration::DiagnosticGroup> {
        use crate::configuration::DiagnosticGroup;
        match self {
            | Self::FoldedArrayBound | Self::FoldedIntegerConstant =>
                Some(DiagnosticGroup::GnuFoldingConstant),
            | Self::NullPointerArithmetic => Some(DiagnosticGroup::GnuNullPointerArithmetic),
            | Self::UnknownAttribute | Self::UnknownStatementAttribute =>
                Some(DiagnosticGroup::UnknownAttributes),
            | Self::ExcessiveRegsave(_) => Some(DiagnosticGroup::ExcessiveRegsave),
            | Self::IgnoredAttribute
            | Self::IgnoredConvention
            | Self::ConventionOnObject
            | Self::IgnoredParsingType
            | Self::WeakrefWithoutAlias
            | Self::UselessAlignment
            | Self::AttributeAfterDefinition
            | Self::UnsupportedDeclspec
            | Self::DllImportOnInline
            | Self::DllImportRedeclaredInline => Some(DiagnosticGroup::IgnoredAttributes),
            | Self::DllAttributeOnRedeclaration =>
                Some(DiagnosticGroup::DllAttributeOnRedeclaration),
            | Self::DllImportDropped | Self::DllExportAdded =>
                Some(DiagnosticGroup::InconsistentDllimport),
            | Self::CallAttributeWarning => Some(DiagnosticGroup::AttributeWarning),
            | Self::GccAttributeConflict => Some(DiagnosticGroup::GccAttributes),
            | Self::CastCallingConvention => Some(DiagnosticGroup::CastCallingConvention),
            | Self::PsAbi => Some(DiagnosticGroup::Psabi),
            | Self::Deprecated => Some(DiagnosticGroup::DeprecatedDeclarations),
            | Self::ImmediateOutOfRange { .. } => Some(DiagnosticGroup::ArgumentOutsideRange),
            | Self::ConstantConversion(_) => Some(DiagnosticGroup::ConstantConversion),
            | Self::FloatOverflow(_) => Some(DiagnosticGroup::Overflow),
            | Self::ExceptionalConstant(group, _)
            | Self::DiscardedResult(group)
            | Self::IgnoredDiscard(group) => Some(group),
            | Self::PedanticOverflow => Some(DiagnosticGroup::PedanticOverflow),
            | Self::LiteralConversion(_) => Some(DiagnosticGroup::LiteralConversion),
            | Self::ExcessString | Self::ExcessElements(_) =>
                Some(DiagnosticGroup::ExcessInitializers),
            | Self::ReverseStorageArrayAddress
            | Self::StorageOrderPunning
            | Self::StorageOrderConversion => Some(DiagnosticGroup::ScalarStorageOrder),
            | _ => None,
        }
    }

    /// The primary label names what is wrong at the labeled source.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            | Self::PointerConstraint(
                crate::configuration::DiagnosticGroup::PointerToIntCast
                | crate::configuration::DiagnosticGroup::PointerToEnumCast
                | crate::configuration::DiagnosticGroup::VoidPointerToIntCast
                | crate::configuration::DiagnosticGroup::VoidPointerToEnumCast
                | crate::configuration::DiagnosticGroup::IntToPointerCast
                | crate::configuration::DiagnosticGroup::IntToVoidPointerCast,
            ) => "the integer and pointer widths differ",
            | Self::PointerConstraint(_) => "pointer constraint violation",
            | Self::FoldedArrayBound => "folded array bound",
            | Self::FoldedIntegerConstant => "folded integer constant expression",
            | Self::NullPointerArithmetic => "arithmetic on a null pointer",
            | Self::PragmaPackMalformed
            | Self::PragmaPackPopEmpty
            | Self::PragmaPackPopNameAlignment
            | Self::PragmaPackUnterminated
            | Self::PragmaPackShow(_)
            | Self::PragmaPackIgnored => "packing directive",
            | Self::UnsupportedFloat128
            | Self::UnsupportedDecimal
            | Self::UnsupportedInterchangeFloat
            | Self::UnsupportedFloat16
            | Self::UnsupportedBFloat16 => "unsupported floating type",
            | Self::ComplexBFloat16 | Self::ComplexFp16 => "invalid complex type",
            | Self::Fp16Parameter | Self::Fp16Return => "storage-only floating type",
            | Self::InvalidVectorAttribute | Self::InvalidVectorElement =>
                "invalid vector size or element type",
            | Self::InvalidAlignmentAttribute => "alignment must be a power-of-two constant",
            | Self::InvalidStandardAlignment => "invalid alignment specifier",
            | Self::ExcessiveAlignment => "requested alignment exceeds maximum 268435456",
            | Self::UnsupportedScalarStorageOrder => "big-endian storage order is not supported",
            | Self::ItaniumLayoutOnMicrosoftAbi => "System V layout requested here",
            | Self::StorageOrderArgumentCount => "expected one argument",
            | Self::StorageOrderArgument => "expected \"big-endian\" or \"little-endian\"",
            | Self::ReverseStorageAddress | Self::ReverseStorageAtomic =>
                "this scalar is stored in reverse byte order",
            | Self::ReverseStorageArrayAddress
            | Self::ReverseStorageType
            | Self::ReverseStorageFold => "this array is stored in reverse byte order",
            | Self::ReverseStorageExtended => "an x87 extended value in reverse byte order",
            | Self::StorageOrderPunning => "this member has another storage order",
            | Self::StorageOrderConversion => "the pointed-to storage orders differ",
            | Self::MisplacedFenvAccess | Self::MisplacedFenvRound => "misplaced pragma",
            | Self::FenvRoundUnmodelled => "rounds in the constant mode",
            | Self::InvalidModeAttribute => "invalid scalar machine mode",
            | Self::EnumModeTooSmall => "mode too narrow for the enumeration's values",
            | Self::EnumeratorBeyondInt128 => "above the signed 128-bit range",
            | Self::IgnoredTransparentUnion => "this union cannot be made transparent",
            | Self::UselessAlignment | Self::UselessGccAlignment =>
                "this declaration declares no object to align",
            | Self::TransparentUnionNotUnion => "not a union type",
            | Self::TransparentUnionNotDefinition => "not a union definition",
            | Self::TransparentUnionPlacement(_) => "applies to no type here",
            | Self::InvalidVectorOperand => "invalid vector operands",
            | Self::InvalidVectorBuiltin => "invalid vector builtin operands",
            | Self::InvalidImmediate => "expected an integer constant expression in range",
            | Self::ImmediateOutOfRange { .. } => "outside the builtin's valid range",
            | Self::GccImmediate(_) => "outside the immediate's valid range",
            | Self::ScaleImmediate => "not a gather or scatter scale",
            | Self::RoundingImmediate => "not an embedded rounding operand",
            | Self::InvalidAsm(fault) => fault.label(),
            | Self::InvalidInference(fault) => fault.label(),
            | Self::InvalidConstexpr(fault) => fault.label(),
            | Self::Hardbool(fault) => fault.label(),
            | Self::InvalidMachineEntry(fault) => fault.label(),
            | Self::ExcessiveRegsave(_) => "saves every register the callee may change",
            | Self::CallAttribute | Self::CallAttributeWarning => "function attribute diagnostic",
            | Self::PsAbi => "the vector's convention depends on the feature",
            | Self::Deprecated => "deprecated declaration used here",
            | Self::Unavailable => "unavailable declaration used here",
            | Self::DiscardedResult(_) => "value discarded here",
            | Self::NoViableOverload => "no viable overload",
            | Self::AmbiguousOverload => "ambiguous overload",
            | Self::UnknownAttribute | Self::UnknownStatementAttribute => "unknown attribute",
            | Self::IgnoredAttribute
            | Self::TargetAttribute(_)
            | Self::AttributeWarning(_)
            | Self::GccAttributeConflict
            | Self::AllocSizeAttribute(_)
            | Self::NonstringPlacement(_)
            | Self::TypePositionAttribute(..)
            | Self::IgnoredDiscard(_) => "attribute ignored here",
            | Self::IgnoredConvention => "convention not supported on this target",
            | Self::IgnoredParsingType => "attribute ignored in a type name",
            | Self::AttributeArguments => "invalid attribute arguments",
            | Self::AttributeRequiresConstant => "priority is not an integer constant",
            | Self::InvalidPriority => "priority outside 0 to 65535",
            | Self::ReservedPriority => "reserved priority",
            | Self::AttributeSubject => "not a function or global variable",
            | Self::InvalidTargetAttribute => "invalid target attribute",
            | Self::ConventionMismatch => "calling convention mismatch",
            | Self::CastCallingConvention => "cast between incompatible calling conventions",
            | Self::ConventionOnObject => "calling convention on no function type",
            | Self::AttributeError => "invalid attribute",
            | Self::UnsupportedCopy => "copy not carried here",
            | Self::Multiversion(_) => "invalid version of a multiversioned function",
            | Self::InvalidAllocSizeAttribute => "invalid alloc_size attribute",
            | Self::WeakInternal => "weak declaration without external linkage",
            | Self::AliasDefinition => "definition with an alias attribute",
            | Self::AliasTarget => "alias target is not defined here",
            | Self::IfuncTarget => "no function defined here",
            | Self::AliasKind => "alias and target differ in kind",
            | Self::IfuncResolver => "this resolver returns no pointer",
            | Self::WeakrefLinkage => "this has external linkage",
            | Self::WeakrefAlias => "no target named",
            | Self::WeakrefWithoutAlias => "no alias names its target",
            | Self::WeakAfterStatic => "an earlier declaration is static",
            | Self::WeakUndeclared => "no declaration answers this name",
            | Self::AmbiguousWeakAlias => "the pragma declared this name again",
            | Self::UnterminatedString => "the array drops the null character",
            | Self::CxxUnterminatedString => "C++ needs room for the null character",
            | Self::AliasCycle => "alias is part of a cycle",
            | Self::AliasTypeMismatch => "alias type differs from its target's",
            | Self::SectionMismatch => "different section",
            | Self::BssFunction => "function in a BSS section",
            | Self::BssInitializer => "non-zero initializer in a BSS section",
            | Self::BssFixups => "address initializer in a BSS section",
            | Self::InvalidVisibility => "unsupported visibility",
            | Self::CleanupNotFunction => "not a function",
            | Self::CleanupOverloadSet => "not a single function",
            | Self::CleanupParameterCount => "cleanup function must take one parameter",
            | Self::CleanupParameterType => "parameter type is incompatible with the variable",
            | Self::JumpIntoCleanupScope | Self::SwitchIntoCleanupScope =>
                "jump bypasses a cleanup variable's initialization",
            | Self::IndirectJumpCleanupScope => "indirect jump crosses a cleanup scope",
            | Self::AttributeAfterDefinition => "ignored after the definition",
            | Self::UnevaluatedStringPrefix => "prefix ignored",
            | Self::UnsupportedDeclspec => "not a __declspec attribute",
            | Self::DllImportOnInline | Self::DllImportRedeclaredInline =>
                "inline function not imported",
            | Self::DllAttributeOnRedeclaration | Self::DllAttributeAfterUse =>
                "DLL storage added on a redeclaration",
            | Self::DllImportDropped => "dllimport dropped",
            | Self::DllExportAdded => "dllexport added",
            | Self::DllInternal => "no external linkage",
            | Self::DllThreadLocal => "thread-local",
            | Self::DllImportFunctionDefinition => "imported function defined here",
            | Self::DllImportDataDefinition => "imported data defined here",
            | Self::DllExportHidden | Self::DllImportVisibility => "visibility conflicts",
            | Self::UnknownTypedef => "not a typedef name in this scope",
            | Self::UndeclaredIdentifier | Self::UndeclaredOutsideFunction => "not declared",
            | Self::PredefinedOutsideFunction => "used outside a function",
            | Self::ImplicitLibraryFunction(_) => "library prototype used here",
            | Self::InvalidAddressOperand => "cannot take this address",
            | Self::BuiltinRequiresCall => "builtin must be directly called",
            | Self::BuiltinRequiresHeader => "use of a builtin whose library type is undeclared",
            | Self::InvalidObjectSizeMode | Self::InvalidPrefetchLocality =>
                "expected an integer constant from 0 to 3",
            | Self::InvalidBuiltinProbability => "expected a constant probability from 0 to 1",
            | Self::InvalidFrameLevel => "expected an integer constant frame level",
            | Self::InvalidLongjmpValue => "expected the constant 1",
            | Self::ClearPaddingOperand => "not a pointer to an object with defined padding",
            | Self::StaticChainOperand => "not a call and a pointer",
            | Self::InvalidAllocaMaximum => "expected a constant",
            | Self::ConstantConversion(_) => "the converted value differs",
            | Self::FloatOverflow(_) | Self::LiteralConversion(_) | Self::PedanticOverflow =>
                "the value is not the integer's",
            | Self::ExceptionalConstant(..) => "this operation has no defined value",
            | Self::PedanticConstant(_) => "folded, but not a constant expression",
            | Self::C2yExtension(_) => "C2y syntax before C2y",
            | Self::CompilerRefusal(_) => "the selected compiler refuses this",
            | Self::CompilerWarning(_) => "this value is replaced",
            | Self::ExcessString => "characters past the array's end are dropped",
            | Self::InvalidBuiltinAlignment => "expected a constant power-of-two alignment",
            | Self::InvalidPrefetchReadWrite => "expected an integer constant of 0 or 1",
            | Self::InvalidUnaryOperand | Self::InvalidAdditiveOperands =>
                "operand type is not allowed here",
            | Self::ExpectedModifiableLvalue => "not a modifiable lvalue",
            | Self::ReadOnlyLocation => "writes a read-only object",
            | Self::InvalidSubscript => "invalid subscript operands",
            | Self::InvalidArithmeticOperands => "operands are not arithmetic",
            | Self::MixedDecimalOperands(_) => "decimal operand with another floating domain",
            | Self::InvalidIntegerOperands => "operands are not integers",
            | Self::InvalidLogicalOperands => "operands are not scalar",
            | Self::InvalidComparisonOperands => "operands cannot be compared",
            | Self::InvalidConditionalOperands => "operands do not have a common type",
            | Self::InvalidAssignment => "value cannot be assigned to this type",
            | Self::InvalidCast => "invalid conversion",
            | Self::InvalidSizeof => "operand has no size",
            | Self::IncompleteValue => "value of incomplete type",
            | Self::InvalidMemberAccess => "no such member",
            | Self::IncompleteMemberAccess => "incomplete record",
            | Self::VoidValueUsed => "void value",
            | Self::InvalidCall => "not a callable function",
            | Self::InvalidArgumentCount => "wrong number of arguments",
            | Self::TooFewArguments => "too few arguments",
            | Self::TooManyArguments => "too many arguments",
            | Self::AnnotationArgument => "not a wide string literal",
            | Self::CpuBuiltinNotLiteral => "not a string literal",
            | Self::CpuBuiltinParameter | Self::CpuNameUnknown | Self::CpuFeatureUnknown =>
                "not a name this builtin knows",
            | Self::CpuBuiltinTarget => "not on this target",
            | Self::SelectAnySubject => "not a data item with external linkage",
            | Self::InvalidArgumentType => "argument does not convert to the parameter type",
            | Self::InvalidCompoundLiteral => "invalid compound literal type",
            | Self::RegisterArrayAddress => "takes the address of a register array",
            | Self::LiteralStorageClass => "Clang takes no storage class here",
            | Self::InvalidCondition => "condition is not scalar",
            | Self::InvalidSwitchExpression => "controlling expression is not an integer",
            | Self::FailedAssertion => "assertion is false",
            | Self::InvalidInitializer => "invalid initializer",
            | Self::NonConstantArrayInitializer => "not a constant array",
            | Self::ExcessInitializer | Self::ExcessElements(_) | Self::ExcessCharArray =>
                "no subobject is left to initialize",
            | Self::FlexibleArrayInitializer => "initializes a flexible array member",
            | Self::FlexibleArrayBraces => "not a brace-enclosed list",
            | Self::FlexibleArrayDesignator => "designates inside a flexible array member",
            | Self::InitializerOverride | Self::PartialInitializerOverride =>
                "overrides an earlier initializer",
            | Self::InvalidDesignator => "no such subobject",
            | Self::NonConstantInitializer => "not a constant expression",
            | Self::InvalidStorage => "external declaration",
            | Self::InvalidFunctionStorage => "function declared in a block",
            | Self::ThreadLocalFunction => "declared as a function",
            | Self::ThreadLocalBlockScope => "automatic object at block scope",
            | Self::ThreadLocalAfterNonThreadLocal => "declared thread-local here",
            | Self::NonThreadLocalAfterThreadLocal => "declared without thread storage here",
            | Self::LinkedBlockInitializer => "initializer is not allowed here",
            | Self::InvalidRestrict => "restrict on a non-object pointer",
            | Self::QualifiedFunction => "function type qualifiers are ignored",
            | Self::InvalidInline => "inline applies only to functions other than main",
            | Self::InlineParameter => "parameters are objects, not functions",
            | Self::InvalidDerivedType => "invalid element or return type",
            | Self::InvalidArrayBound => "invalid array size",
            | Self::InvalidStarBound => "`[*]` is not allowed here",
            | Self::ObjectTooLarge | Self::ObjectTooLargeForClang => "too large",
            | Self::VariableMember => "variably modified member",
            | Self::FileScopeVariableType => "variably modified type",
            | Self::IncompatibleDeclaration | Self::IncompatibleIntrinsicDeclaration =>
                "conflicting type",
            | Self::IntrinsicDefinition => "defines a compiler intrinsic",
            | Self::DuplicateDeclaration | Self::TypedefRedeclaration => "declared again here",
            | Self::ConflictingLinkage => "linkage conflicts with the previous declaration",
            | Self::TagKindMismatch => "different tag kind",
            | Self::TagRedefinition | Self::DuplicateDefinition => "defined again here",
            | Self::InvalidConstant | Self::InvalidChooseCondition =>
                "not an integer constant expression",
            | Self::ConstantOverflow => "overflow or invalid operation",
            | Self::EnumeratorRange => "no supported enum type holds this value with the others",
            | Self::InvalidEnumUnderlyingType => "not a valid underlying type",
            | Self::AmbiguousEnumerator => "declared by both definitions",
            | Self::EnumUnderlyingMismatch => "another underlying type",
            | Self::EnumFixedMismatch => "fixed underlying type given or omitted here",
            | Self::MisplacedEnumUnderlyingType => "underlying type not allowed here",
            | Self::EnumeratorUnderlyingRange { implicit: false } =>
                "value outside the underlying type",
            | Self::EnumeratorUnderlyingRange { implicit: true } =>
                "one past the underlying type's maximum",
            | Self::InvalidMember => "incomplete member type",
            | Self::DuplicateMember => "member declared again here",
            | Self::InvalidBitFieldType => "not an integer type",
            | Self::InvalidBitFieldWidth => "invalid width",
            | Self::NonPositiveBitIntWidth
            | Self::SignedBitIntWidth
            | Self::BitIntWidthTooLarge => "invalid _BitInt width",
            | Self::NamedZeroWidthBitField => "named zero-width bit-field",
            | Self::TypeofBitField => "a bit-field",
            | Self::FileScopeStatementExpression => "outside a function",
            | Self::InvalidParameter => "invalid parameter declaration",
            | Self::IncompleteObject => "incomplete type",
            | Self::InvalidFunctionDefinition => "not a function declarator",
            | Self::FunctionDefinitionStorage => "storage class is not allowed on a definition",
            | Self::NestedFunctionStorage => "storage class is not allowed on a nested definition",
            | Self::NestedFunctionInParameter => "nested definition in a parameter declaration",
            | Self::InvalidRegisterName | Self::UnknownRegisterName => "not a register name",
            | Self::InaccessibleRegister => "not accessible on this target",
            | Self::RegisterNotGeneral => "not a register a variable can live in",
            | Self::RegisterUnsuitableType => "the register cannot hold this type",
            | Self::GlobalRegisterInitializer => "a register has no initial value",
            | Self::GlobalRegisterStack => "an x87 stack register",
            | Self::GlobalRegisterCallClobbered => "a call may change this register",
            | Self::GlobalRegisterShared => "another variable has this register",
            | Self::GlobalRegisterUnsuitable => "not a reserved register",
            | Self::GlobalRegisterType => "not an integer or a pointer",
            | Self::GlobalRegisterSize => "not the size of the register",
            | Self::IncompleteFunctionReturn => "incomplete return type",
            | Self::InvalidDefinitionParameterList => "invalid parameter list for a definition",
            | Self::UnnamedDefinitionParameter => "parameter has no name",
            | Self::IncompleteDefinitionParameter => "incomplete parameter type",
            | Self::DefinitionStarArray => "`[*]` is not allowed in a definition",
            | Self::Unused(rule) => rule.label(),
            | Self::BoolOperation(_) => "a truth value's bits",
            | Self::Main(_) => "nonportable declaration of main",
            | Self::SignCompare | Self::SignCompareEquality =>
                "signed operand converts to unsigned",
            | Self::CastQual => "the cast drops a qualifier",
            | Self::IncompatibleImplicitBuiltin => "implicitly declared here",
            | Self::StringPlusInt => "a pointer into the string",
            | Self::ClDivideByZero => "the divisor is zero",
            | Self::ClError(_) => "here",
            | Self::ClReturnFlow { .. } => "control reaches the end of the function",
            | Self::ValueWarning(crate::configuration::DiagnosticGroup::Assume) =>
                "this operand is never evaluated",
            | Self::ValueWarning(crate::configuration::DiagnosticGroup::GccAttributes) =>
                "this pattern changes in the conversion",
            | Self::ValueWarning(_) => "this value is not what it seems",
            | Self::Uninitialized(_) => "this may read an indeterminate value",
            | Self::TypeLimits(_) => "the types decide this comparison",
            | Self::ShadowOrBody(_) => "this may not be what it looks like",
            | Self::Parentheses(_) => "this may not group as written",
            | Self::KnrPromotedParameter => "the prototype gives it another type",
            | Self::DeprecatedNonPrototype | Self::Prototype(..) => "no prototype",
            | Self::Nonnull(crate::configuration::DiagnosticGroup::Nonnull, _) =>
                "this argument is null",
            | Self::Nonnull(..) => "this is never null",
            | Self::CallArgumentCount => "the definition takes another number",
            | Self::SwitchCases(_) => "this switch may not handle every value",
            | Self::ReturnFlow(_) => "control can reach this point",
            | Self::Fallthrough(crate::configuration::DiagnosticGroup::FallthroughPlacement)
            | Self::FallthroughPlacement => "no case label follows",
            | Self::MustTail => "this call must reuse the caller's frame",
            | Self::GccStatementAttributes => "a declaration must follow the attributes",
            | Self::Fallthrough(_) => "control can fall through here",
            | Self::MissingFieldInitializer => "later members are left zero",
            | Self::Format(group, _) => {
                use crate::configuration::DiagnosticGroup as G;
                match group {
                    | G::FormatExtraArgs => "no conversion uses this argument",
                    | G::FormatInsufficientArgs => "no argument for this conversion",
                    | G::FormatZeroLength => "empty format string",
                    | G::FormatSecurity | G::FormatNonliteral => "not a string literal",
                    | G::FormatInvalidSpecifier => "no such conversion",
                    | G::FormatContainsNul => "null character in the format",
                    | G::MissingFormatAttribute => "format passed on",
                    | G::GccAttributes | G::IgnoredAttributes | G::GccCompat => "this attribute",
                    | _ => "does not match the format",
                }
            },
            | Self::FormatAttribute | Self::FormatAttributeCount(_) => "this attribute",
            | Self::IncompleteInternalTentative => "declared with an incomplete type",
            | Self::IncompleteTentativeDefinition =>
                "still incomplete at the end of the translation unit",
            | Self::TentativeArrayAssumedOne => "array assumed to have one element",
            | Self::UndefinedInternal(None) => "used here but never defined",
            | Self::UndefinedInternal(Some(_)) => "declared here but never defined",
            | Self::UnusedStaticFunction => "never defined",
            | Self::InlineInternalReference => "internal identifier in an inline definition",
            | Self::InlineStaticObject => "modifiable static object in an inline definition",
            | Self::VoidReturnMismatch => "value returned from a void function",
            | Self::ReturnMismatch => "no return value",
            | Self::ImplicitFunctionDeclaration => "undeclared function called here",
            | Self::ImplicitInt
            | Self::ImplicitIntReturn
            | Self::ImplicitIntTypeName
            | Self::TypeSpecifierRequired => "no type specifier",
            | Self::ImplicitIntParameter => "undeclared parameter",
            | Self::DeclarationMissingParameterType | Self::IdentifierListDeclaration =>
                "parameter names without types",
            | Self::InvalidReturnConversion => "value cannot be returned as the result type",
            | Self::InvalidForDeclaration => "not an automatic object",
            | Self::DuplicateLabel => "label defined again here",
            | Self::UndefinedLabel => "label is never defined",
            | Self::DuplicateLocalLabel => "local label declared again here",
            | Self::UndefinedLocalLabel => "local label is never defined",
            | Self::JumpIntoVariableScope | Self::SwitchIntoVariableScope =>
                "jumps into a variably modified scope",
            | Self::JumpIntoStatementExpression | Self::SwitchIntoStatementExpression =>
                "jumps into a statement expression",
            | Self::IndirectJumpIntoVariableScope => "may jump into a variably modified scope",
            | Self::IndirectJumpIntoStatementExpression => "may jump into a statement expression",
            | Self::InvalidComputedGoto => "not convertible to `const void *`",
            | Self::IndirectGotoWithoutLabels => "no label of this function has its address taken",
            | Self::JumpIntoSehBlock | Self::SwitchIntoSehBlock =>
                "jumps into a structured exception handling block",
            | Self::IndirectJumpSehBlock => "may cross a structured exception handling block",
            | Self::LeaveOutsideTry => "not in a __try block",
            | Self::JumpOutOfFinally => "leaves a __finally block",
            | Self::LabelAddressOutsideFunction => "label address outside a function",
            | Self::CaseOutsideSwitch => "not in a switch statement",
            | Self::EmptyCaseRange => "empty case range",
            | Self::BreakOutsideLoopOrSwitch => "not in a loop or switch",
            | Self::ContinueOutsideLoop => "not in a loop",
            | Self::NamedJump(fault) => fault.label(),
            | Self::DuplicateCase => "case value repeated here",
            | Self::InvalidVaList => "not a modifiable va_list",
            | Self::InvalidVaArgType => "not a complete object type",
            | Self::VaStartOutsideVariadic => "function is not variadic",
            | Self::InvalidOffsetof => "invalid member designator",
            | Self::InvalidAtomicType => "invalid atomic operand type",
            | Self::InvalidGenericSelection => "invalid generic association list",
            | Self::InvalidAtomicOperand => "invalid atomic builtin operand",
            | Self::AtomicBuiltinBitInt => "a _BitInt object",
            | Self::AtomicOperandSize => "not a power-of-two size",
            | Self::AtomicOperandBytes => "more than 16 bytes",
            | Self::OverflowBuiltinBitInt => "a signed _BitInt of more than 128 bits",
            | Self::OverflowBuiltinOperand => "not an integer this operation takes",
            | Self::AtomicGenericOperand =>
                "not a pointer to an object of the atomic object's size",
            | Self::OverflowBuiltinResult => "not a pointer to a modifiable integer it takes",
            | Self::BitBuiltinNotInteger => "not an integer",
            | Self::BitBuiltinSigned => "has a signed type",
            | Self::BitBuiltinUnsigned => "has an unsigned type",
            | Self::BitBuiltinBoolOrEnum => "has a boolean or enumerated type",
            | Self::BitBuiltinFallback => "not of type int after promotion",
            | Self::BitBuiltinRotateCount => "not a valid rotation count",
            | Self::InvalidAtomicOrder => "invalid memory order",
            | Self::InvalidAtomicFailureOrder => "invalid failure memory order",
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "Keep semantic diagnostic headlines and their standard notes in one exhaustive \
                  table."
    )]
    pub(crate) fn explanation(self) -> (&'static str, &'static str) {
        match self {
            | Self::CallAttribute
            | Self::CallAttributeWarning
            | Self::PsAbi
            | Self::Deprecated
            | Self::Unavailable
            | Self::DiscardedResult(_)
            | Self::IgnoredDiscard(_)
            | Self::NoViableOverload
            | Self::AmbiguousOverload
            | Self::UnknownAttribute
            | Self::UnknownStatementAttribute
            | Self::IgnoredAttribute
            | Self::IgnoredConvention
            | Self::IgnoredParsingType
            | Self::AttributeArguments
            | Self::AttributeRequiresConstant
            | Self::InvalidPriority
            | Self::ReservedPriority
            | Self::AttributeSubject
            | Self::TargetAttribute(_)
            | Self::AttributeWarning(_)
            | Self::GccAttributeConflict
            | Self::AttributeError
            | Self::InvalidTargetAttribute
            | Self::UnsupportedCopy
            | Self::ConventionMismatch
            | Self::CastCallingConvention
            | Self::ConventionOnObject
            | Self::Multiversion(_)
            | Self::AllocSizeAttribute(_)
            | Self::InvalidAllocSizeAttribute
            | Self::WeakInternal
            | Self::AliasDefinition
            | Self::AliasTarget
            | Self::IfuncTarget
            | Self::AliasKind
            | Self::IfuncResolver
            | Self::WeakrefLinkage
            | Self::WeakrefAlias
            | Self::WeakrefWithoutAlias
            | Self::WeakAfterStatic
            | Self::AliasCycle
            | Self::AliasTypeMismatch
            | Self::SectionMismatch
            | Self::BssFunction
            | Self::BssInitializer
            | Self::BssFixups
            | Self::InvalidVisibility
            | Self::CleanupNotFunction
            | Self::CleanupOverloadSet
            | Self::CleanupParameterCount
            | Self::CleanupParameterType
            | Self::JumpIntoCleanupScope
            | Self::SwitchIntoCleanupScope
            | Self::IndirectJumpCleanupScope
            | Self::AttributeAfterDefinition
            | Self::UnevaluatedStringPrefix
            | Self::UnsupportedDeclspec
            | Self::DllImportOnInline
            | Self::DllImportRedeclaredInline
            | Self::DllAttributeOnRedeclaration
            | Self::DllAttributeAfterUse
            | Self::DllImportDropped
            | Self::DllExportAdded
            | Self::DllInternal
            | Self::DllThreadLocal
            | Self::DllImportFunctionDefinition
            | Self::DllImportDataDefinition
            | Self::DllExportHidden
            | Self::DllImportVisibility
            | Self::WeakUndeclared
            | Self::AmbiguousWeakAlias => self.attribute_explanation(),
            | Self::CxxUnterminatedString => (
                "initializer-string for character array is too long for C++",
                "C++ [dcl.init.string]: a character array a string literal initializes needs \
                 room for its null character, which C99 §6.7.8p14 lets it drop",
            ),
            | Self::TypePositionAttribute(..) => (
                "attribute ignored in a type position",
                "C23 §6.7.1p9, §6.7.7.2p1: a list after a declaration specifier or a declarator \
                 appertains to that type",
            ),
            | Self::NonstringPlacement(_) => (
                "nonstring attribute ignored",
                "Clang Attributes Reference, nonstring: the attribute applies to a variable or \
                 member of character array type, written where it appertains to the declaration",
            ),
            | Self::UnterminatedString => (
                "initializer-string for character array is too long for its null character",
                "C99 §6.7.8p14: an array whose size is known stores the characters of the string \
                 literal that fit, its null character included only when there is room",
            ),
            | Self::FoldedArrayBound => (
                "variable length array folded to constant array as an extension",
                "C99 §6.7.5.2p4: a non-ICE bound declares a variable length array",
            ),
            | Self::FoldedIntegerConstant => (
                "expression is not an integer constant expression; folding it to a constant is a GNU extension",
                "C99 §6.6p6: an integer constant expression reads no object and converts no pointer",
            ),
            | Self::NullPointerArithmetic => (
                "arithmetic on a null pointer treated as a cast from integer to pointer is a GNU extension",
                "C99 §6.6p10 permits additional constant forms",
            ),
            | Self::PointerConstraint(group @ (crate::configuration::DiagnosticGroup::PointerToIntCast
            | crate::configuration::DiagnosticGroup::PointerToEnumCast
            | crate::configuration::DiagnosticGroup::VoidPointerToIntCast
            | crate::configuration::DiagnosticGroup::VoidPointerToEnumCast
            | crate::configuration::DiagnosticGroup::IntToPointerCast
            | crate::configuration::DiagnosticGroup::IntToVoidPointerCast)) => (
                match group {
                    | crate::configuration::DiagnosticGroup::PointerToIntCast => "cast from pointer to integer of different size",
                    | crate::configuration::DiagnosticGroup::PointerToEnumCast => "cast from pointer to smaller enumeration type",
                    | crate::configuration::DiagnosticGroup::VoidPointerToIntCast => "cast from 'void *' to smaller integer type",
                    | crate::configuration::DiagnosticGroup::VoidPointerToEnumCast => "cast from 'void *' to smaller enumeration type",
                    | crate::configuration::DiagnosticGroup::IntToPointerCast => "cast to pointer from integer of different size",
                    | _ => "cast to 'void *' from smaller integer type",
                },
                "C99 §6.3.2.3p5-6: the result of converting between a pointer and an integer is implementation-defined and may not be representable",
            ),
            | Self::PointerConstraint(group) => (
                match group {
                    | crate::configuration::DiagnosticGroup::CompareDistinctPointerTypes => "comparison of distinct pointer types",
                    | crate::configuration::DiagnosticGroup::IncompatiblePointerTypes => "incompatible pointer types in conversion",
                    | crate::configuration::DiagnosticGroup::NonLiteralNullConversion => "expression which evaluates to zero treated as a null pointer constant",
                    | crate::configuration::DiagnosticGroup::PointerCompare => "comparison between pointer and zero character constant",
                    | crate::configuration::DiagnosticGroup::NullConversion => "implicit conversion of nullptr constant to bool",
                    | crate::configuration::DiagnosticGroup::PointerBoolConversion => "address always evaluates to true in a boolean context",
                    | crate::configuration::DiagnosticGroup::CastCallingConvention => "cast between incompatible calling conventions",
                    | crate::configuration::DiagnosticGroup::VoidPtrDereference => "dereferencing void pointer",
                    | crate::configuration::DiagnosticGroup::Nonnull => "null passed to a callee that requires a non-null argument",
                    | crate::configuration::DiagnosticGroup::PointerSign => "conversion between pointers to integer types with different sign",
                    | crate::configuration::DiagnosticGroup::PointerQualifiers => "pointer conversion discards qualifiers, including nested pointer qualifiers",
                    | crate::configuration::DiagnosticGroup::DiscardedArrayQualifiers => "pointer conversion discards qualifiers of array elements",
                    | crate::configuration::DiagnosticGroup::IncompatibleFunctionPointerTypes => "incompatible function pointer types in conversion",
                    | crate::configuration::DiagnosticGroup::IntConversion => "incompatible integer and pointer conversion",
                    | crate::configuration::DiagnosticGroup::PointerIntegerCompare => "comparison between pointer and integer",
                    | crate::configuration::DiagnosticGroup::OrderedCompareFunctionPointers => "ordered comparison of function pointers",
                    | crate::configuration::DiagnosticGroup::OrderedPointerIntegerCompare => "ordered comparison between pointer and integer",
                    | crate::configuration::DiagnosticGroup::PointerTypeMismatch
                    | crate::configuration::DiagnosticGroup::GccConditionalPointerMismatch => "pointer type mismatch in conditional expression",
                    | crate::configuration::DiagnosticGroup::ConditionalTypeMismatch => "pointer/integer type mismatch in conditional expression",
                    | crate::configuration::DiagnosticGroup::PointerToIntCast
                    | crate::configuration::DiagnosticGroup::PointerToEnumCast
                    | crate::configuration::DiagnosticGroup::VoidPointerToIntCast
                    | crate::configuration::DiagnosticGroup::VoidPointerToEnumCast
                    | crate::configuration::DiagnosticGroup::IntToPointerCast
                    | crate::configuration::DiagnosticGroup::IntToVoidPointerCast
                    | crate::configuration::DiagnosticGroup::ArgumentOutsideRange
                    | crate::configuration::DiagnosticGroup::NewlineEof
                    | crate::configuration::DiagnosticGroup::Undef
                    | crate::configuration::DiagnosticGroup::PredefinedOutsideFunction
                    | crate::configuration::DiagnosticGroup::UnknownWarningOption
                    | crate::configuration::DiagnosticGroup::UnknownAttributes
                    | crate::configuration::DiagnosticGroup::ScalarStorageOrder
                    | crate::configuration::DiagnosticGroup::IgnoredAttributes
                    | crate::configuration::DiagnosticGroup::FunctionMultiversion
                    | crate::configuration::DiagnosticGroup::TargetClonesMixedSpecifiers
                    | crate::configuration::DiagnosticGroup::ExcessiveRegsave
                    | crate::configuration::DiagnosticGroup::AttributeWarning
                    | crate::configuration::DiagnosticGroup::Psabi
                    | crate::configuration::DiagnosticGroup::DllAttributeOnRedeclaration
                    | crate::configuration::DiagnosticGroup::InconsistentDllimport
                    | crate::configuration::DiagnosticGroup::UnknownStdcPragma
                    | crate::configuration::DiagnosticGroup::IgnoredPragmas
                    | crate::configuration::DiagnosticGroup::UnknownEscapeSequence
                    | crate::configuration::DiagnosticGroup::InvalidSourceEncoding
                    | crate::configuration::DiagnosticGroup::UnknownPragmas
                    | crate::configuration::DiagnosticGroup::UnusedFunction
                    | crate::configuration::DiagnosticGroup::UndefinedInternal
                    | crate::configuration::DiagnosticGroup::GccUndefinedInternal
                    | crate::configuration::DiagnosticGroup::WeakUndeclared
                    | crate::configuration::DiagnosticGroup::MalformedWarningCheck
                    | crate::configuration::DiagnosticGroup::UnterminatedStringInitialization
                    | crate::configuration::DiagnosticGroup::CxxUnterminatedStringInitialization
                    | crate::configuration::DiagnosticGroup::CxxCompat
                    | crate::configuration::DiagnosticGroup::InitializerOverrides
                    | crate::configuration::DiagnosticGroup::GnuFoldingConstant
                    | crate::configuration::DiagnosticGroup::GnuDesignator
                    | crate::configuration::DiagnosticGroup::GnuNullPointerArithmetic
                    | crate::configuration::DiagnosticGroup::ConstantPromotion
                    | crate::configuration::DiagnosticGroup::ConstantConversion
                    | crate::configuration::DiagnosticGroup::ImplicitConstIntFloatConversion
                    | crate::configuration::DiagnosticGroup::ImplicitIntFloatConversion
                    | crate::configuration::DiagnosticGroup::Overflow
                    | crate::configuration::DiagnosticGroup::IntegerOverflow
                    | crate::configuration::DiagnosticGroup::ShiftCountOverflow
                    | crate::configuration::DiagnosticGroup::ShiftCountNegative
                    | crate::configuration::DiagnosticGroup::DivByZero
                    | crate::configuration::DiagnosticGroup::DivisionByZero
                    | crate::configuration::DiagnosticGroup::ShiftOverflow
                    | crate::configuration::DiagnosticGroup::GccShiftOverflow
                    | crate::configuration::DiagnosticGroup::ShiftNegativeValue
                    | crate::configuration::DiagnosticGroup::Multichar
                    | crate::configuration::DiagnosticGroup::MissingDeclarations
                    | crate::configuration::DiagnosticGroup::GccEmptyDeclaration
                    | crate::configuration::DiagnosticGroup::TccWarning
                    | crate::configuration::DiagnosticGroup::PedanticOverflow
                    | crate::configuration::DiagnosticGroup::Normalized
                    | crate::configuration::DiagnosticGroup::PedanticNormalized
                    | crate::configuration::DiagnosticGroup::Assume
                    | crate::configuration::DiagnosticGroup::Conversion
                    | crate::configuration::DiagnosticGroup::SignConversion
                    | crate::configuration::DiagnosticGroup::Shorten64To32
                    | crate::configuration::DiagnosticGroup::ImplicitIntConversion
                    | crate::configuration::DiagnosticGroup::ImplicitIntConversionOnNegation
                    | crate::configuration::DiagnosticGroup::ImplicitFloatConversion
                    | crate::configuration::DiagnosticGroup::FloatConversion
                    | crate::configuration::DiagnosticGroup::FloatOverflowConversion
                    | crate::configuration::DiagnosticGroup::FloatZeroConversion
                    | crate::configuration::DiagnosticGroup::StringConversion
                    | crate::configuration::DiagnosticGroup::EnumConversion
                    | crate::configuration::DiagnosticGroup::ImplicitEnumEnumCast
                    | crate::configuration::DiagnosticGroup::EnumFloatConversion
                    | crate::configuration::DiagnosticGroup::EnumEnumConversion
                    | crate::configuration::DiagnosticGroup::AnonEnumEnumConversion
                    | crate::configuration::DiagnosticGroup::EnumCompareConditional
                    | crate::configuration::DiagnosticGroup::EnumCompare
                    | crate::configuration::DiagnosticGroup::BitFieldConstantConversion
                    | crate::configuration::DiagnosticGroup::SingleBitBitFieldConstantConversion
                    | crate::configuration::DiagnosticGroup::SignCompare
                    | crate::configuration::DiagnosticGroup::SignCompareEquality
                    | crate::configuration::DiagnosticGroup::ClConstantCondition
                    | crate::configuration::DiagnosticGroup::ClFloatingConversion
                    | crate::configuration::DiagnosticGroup::ClWideConversion
                    | crate::configuration::DiagnosticGroup::ClIntConversion
                    | crate::configuration::DiagnosticGroup::ClTruncation
                    | crate::configuration::DiagnosticGroup::ClNarrowingConversion
                    | crate::configuration::DiagnosticGroup::ClSignedConversion
                    | crate::configuration::DiagnosticGroup::ReturnLocalAddr
                    | crate::configuration::DiagnosticGroup::ReturnStackAddress
                    | crate::configuration::DiagnosticGroup::TypeLimits
                    | crate::configuration::DiagnosticGroup::TautologicalConstantCompare
                    | crate::configuration::DiagnosticGroup::TautologicalConstantOutOfRangeCompare
                    | crate::configuration::DiagnosticGroup::TautologicalUnsignedZeroCompare
                    | crate::configuration::DiagnosticGroup::TautologicalTypeLimitCompare
                    | crate::configuration::DiagnosticGroup::TautologicalPointerCompare
                    | crate::configuration::DiagnosticGroup::TautologicalCompare
                    | crate::configuration::DiagnosticGroup::Shadow
                    | crate::configuration::DiagnosticGroup::ShadowLocal
                    | crate::configuration::DiagnosticGroup::ShadowCompatibleLocal
                    | crate::configuration::DiagnosticGroup::ShadowAll
                    | crate::configuration::DiagnosticGroup::EmptyBody
                    | crate::configuration::DiagnosticGroup::Parentheses
                    | crate::configuration::DiagnosticGroup::ChainedComparison
                    | crate::configuration::DiagnosticGroup::LogicalOpParentheses
                    | crate::configuration::DiagnosticGroup::BitwiseOpParentheses
                    | crate::configuration::DiagnosticGroup::ShiftOpParentheses
                    | crate::configuration::DiagnosticGroup::ParenthesesEquality
                    | crate::configuration::DiagnosticGroup::BitwiseConditionalParentheses
                    | crate::configuration::DiagnosticGroup::LogicalNotParentheses
                    | crate::configuration::DiagnosticGroup::DanglingElse
                    | crate::configuration::DiagnosticGroup::SwitchBool
                    | crate::configuration::DiagnosticGroup::KnrPromotedParameter
                    | crate::configuration::DiagnosticGroup::DeprecatedNonPrototype
                    | crate::configuration::DiagnosticGroup::MissingPrototypes
                    | crate::configuration::DiagnosticGroup::StrictPrototypes
                    | crate::configuration::DiagnosticGroup::CastQual
                    | crate::configuration::DiagnosticGroup::BuiltinDeclarationMismatch
                    | crate::configuration::DiagnosticGroup::StringPlusInt
                    | crate::configuration::DiagnosticGroup::ImportPreprocessorDirectivePedantic
                    | crate::configuration::DiagnosticGroup::Deprecated
                    | crate::configuration::DiagnosticGroup::DeprecatedDeclarations
                    | crate::configuration::DiagnosticGroup::UnusedResult
                    | crate::configuration::DiagnosticGroup::CallArgumentCount
                    | crate::configuration::DiagnosticGroup::Switch
                    | crate::configuration::DiagnosticGroup::SwitchEnum
                    | crate::configuration::DiagnosticGroup::SwitchDefault
                    | crate::configuration::DiagnosticGroup::SwitchOutsideRange
                    | crate::configuration::DiagnosticGroup::ConstantSwitchCondition
                    | crate::configuration::DiagnosticGroup::ReturnType
                    | crate::configuration::DiagnosticGroup::InvalidNoreturn
                    | crate::configuration::DiagnosticGroup::GccNoreturn
                    | crate::configuration::DiagnosticGroup::ImplicitFallthrough
                    | crate::configuration::DiagnosticGroup::ImplicitFallthroughPerFunction
                    | crate::configuration::DiagnosticGroup::FallthroughPlacement
                    | crate::configuration::DiagnosticGroup::JumpSehFinally
                    | crate::configuration::DiagnosticGroup::MissingFieldInitializers
                    | crate::configuration::DiagnosticGroup::Format
                    | crate::configuration::DiagnosticGroup::Format2
                    | crate::configuration::DiagnosticGroup::FormatExtraArgs
                    | crate::configuration::DiagnosticGroup::FormatZeroLength
                    | crate::configuration::DiagnosticGroup::FormatContainsNul
                    | crate::configuration::DiagnosticGroup::FormatSecurity
                    | crate::configuration::DiagnosticGroup::FormatNonliteral
                    | crate::configuration::DiagnosticGroup::FormatInvalidSpecifier
                    | crate::configuration::DiagnosticGroup::FormatInsufficientArgs
                    | crate::configuration::DiagnosticGroup::GccAttributes
                    | crate::configuration::DiagnosticGroup::MissingFormatAttribute
                    | crate::configuration::DiagnosticGroup::FormatPedantic
                    | crate::configuration::DiagnosticGroup::FormatTypeConfusion
                    | crate::configuration::DiagnosticGroup::GccCompat
                    | crate::configuration::DiagnosticGroup::Unused
                    | crate::configuration::DiagnosticGroup::Extra
                    | crate::configuration::DiagnosticGroup::UnusedVariable
                    | crate::configuration::DiagnosticGroup::UnusedConstVariable
                    | crate::configuration::DiagnosticGroup::UnusedParameter
                    | crate::configuration::DiagnosticGroup::UnusedButSetVariable
                    | crate::configuration::DiagnosticGroup::UnusedButSetGlobal
                    | crate::configuration::DiagnosticGroup::UnusedButSetParameter
                    | crate::configuration::DiagnosticGroup::UnusedLabel
                    | crate::configuration::DiagnosticGroup::UnusedLocalTypedefs
                    | crate::configuration::DiagnosticGroup::UnusedLocalTypedef
                    | crate::configuration::DiagnosticGroup::UnusedValue
                    | crate::configuration::DiagnosticGroup::UnusedComparison
                    | crate::configuration::DiagnosticGroup::BoolOperation
                    | crate::configuration::DiagnosticGroup::CharSubscripts
                    | crate::configuration::DiagnosticGroup::Uninitialized
                    | crate::configuration::DiagnosticGroup::UninitializedSelfReference
                    | crate::configuration::DiagnosticGroup::SometimesUninitialized
                    | crate::configuration::DiagnosticGroup::UninitializedConstPointer
                    | crate::configuration::DiagnosticGroup::ConditionalUninitialized
                    | crate::configuration::DiagnosticGroup::MissingBraces
                    | crate::configuration::DiagnosticGroup::Main
                    | crate::configuration::DiagnosticGroup::MainExtension
                    | crate::configuration::DiagnosticGroup::MainReturnType
                    | crate::configuration::DiagnosticGroup::MainSpecifier
                    | crate::configuration::DiagnosticGroup::LiteralConversion
                    | crate::configuration::DiagnosticGroup::ExcessInitializers
                    | crate::configuration::DiagnosticGroup::ImplicitFunctionDeclaration
                    | crate::configuration::DiagnosticGroup::ImplicitLibraryFunction
                    | crate::configuration::DiagnosticGroup::ImplicitInt
                    | crate::configuration::DiagnosticGroup::Implicit
                    | crate::configuration::DiagnosticGroup::ReturnMismatch
                    | crate::configuration::DiagnosticGroup::VoidReturnMismatch
                    | crate::configuration::DiagnosticGroup::DeclarationMissingParameterType
                    | crate::configuration::DiagnosticGroup::Pragmas
                    | crate::configuration::DiagnosticGroup::Cpp
                    | crate::configuration::DiagnosticGroup::C23Extensions
                    | crate::configuration::DiagnosticGroup::C11Extensions
                    | crate::configuration::DiagnosticGroup::PragmaMessages
                    | crate::configuration::DiagnosticGroup::ExtraTokens
                    | crate::configuration::DiagnosticGroup::DeprecatedPragma
                    | crate::configuration::DiagnosticGroup::PragmaOnceOutsideHeader
                    | crate::configuration::DiagnosticGroup::PragmaSystemHeaderOutsideHeader
                    | crate::configuration::DiagnosticGroup::IncludeNextOutsideHeader
                    | crate::configuration::DiagnosticGroup::IncludeNextAbsolutePath
                    | crate::configuration::DiagnosticGroup::InvalidPpToken
                    | crate::configuration::DiagnosticGroup::MacroRedefined => "warning-group diagnostic",
                },
                "C99 §6.5.16.1p1, §6.5.15p3, §6.5.9p2, §6.5.8p2, §6.5.2.2p2,p7, §6.8.6.4p3 and §6.7.8p11: pointer constraints require a diagnostic; a warning satisfies §5.1.1.3p1",
            ),
            | Self::PragmaPackMalformed => ("malformed #pragma pack ignored", "C99 §6.10.6p1: implementation-defined GCC/MSVC packing pragma"),
            | Self::PragmaPackPopEmpty => ("#pragma pack(pop, ...) failed: stack empty", "GCC/MSVC pack restores a saved alignment from its stack"),
            | Self::PragmaPackPopNameAlignment => ("specifying both a name and alignment to 'pop' is undefined", "Clang warns and applies the named pop followed by the alignment"),
            | Self::PragmaPackUnterminated => ("unterminated '#pragma pack(push, ...)' at end of file", "restore the saved packing state with #pragma pack(pop)"),
            | Self::PragmaPackShow(_) => ("current #pragma pack alignment value", "GCC/MSVC packing state at this directive"),
            | Self::PragmaPackIgnored => ("'#pragma pack' has no effect with '-fpack-struct' - ignored", "GCC packs every structure under -fpack-struct without a value"),
            | Self::BuiltinRequiresHeader => (
                "this builtin's prototype needs the FILE type of <stdio.h>",
                "GNU extension: the checked stream builtin takes a FILE pointer; Clang rejects its use until FILE is declared",
            ),
            | Self::BuiltinRequiresCall => (
                "builtin functions must be directly called",
                "GNU extension: intrinsic-only builtins have no addressable external function; parentheses and compile-time selections preserve callee designation",
            ),
            | Self::InvalidObjectSizeMode => (
                "the mode argument must be an integer constant from 0 to 3",
                "GNU extension: GCC Object Size Checking requires a constant mode after conversion to int",
            ),
            | Self::InvalidFrameLevel => (
                "the frame level must be an integer constant",
                "GNU extension: GCC requires the level of __builtin_frame_address and __builtin_return_address to be a constant unsigned integer",
            ),
            | Self::PedanticOverflow => (
                "overflow in constant expression",
                "C99 §6.6p4: a constant expression evaluates to a value its type represents; GCC \
                 folds an out-of-range conversion to the nearest bound",
            ),
            | Self::CompilerRefusal(_) => (
                "the selected compiler refuses this",
                "C99 §4p6: an implementation may accept extensions; this compiler does not",
            ),
            | Self::CompilerWarning(_) => (
                "an invalid argument is replaced",
                "GNU extension: GCC replaces this constant argument and warns",
            ),
            | Self::C2yExtension(_) => (
                "syntax C2y adds, used before C2y",
                "Clang -Wc2y-extensions: C2y (WG14 N3259) adds '++' and '--' on complex operands, \
                 which earlier revisions take as an extension",
            ),
            | Self::PedanticConstant(_) => (
                "a value folded where a constant expression is required",
                "C99 §6.6p6: an integer constant expression restricts its operands; GCC folds \
                 this one as an extension",
            ),
            | Self::ExceptionalConstant(..) => (
                "an operation on constants has no defined value",
                "C99 §6.6p4: a constant expression is representable in its type; §6.5p5 and \
                 §6.5.7p3 leave this operation undefined, and the selected compiler folds it \
                 with a warning",
            ),
            | Self::FloatOverflow(_) | Self::LiteralConversion(_) => (
                "floating value converted to an integer type changes",
                "C99 §6.3.1.4p1: a floating value converts to an integer by truncation toward \
                 zero; an integral part out of range is undefined, and GCC and Clang store the \
                 nearest bound, or 0 for a NaN",
            ),
            | Self::ExcessString => (
                "initializer-string is too long for its array",
                "C99 §6.7.8p2 and p14: the string's characters initialize the array's elements; \
                 none may lie outside the array",
            ),
            | Self::ConstantConversion(_) => (
                "implicit conversion changes the value of an integer constant",
                "C99 §6.3.1.3p3: the conversion to a signed type that cannot represent the value \
                 is implementation-defined; bcc, GCC and Clang reduce it modulo 2^N",
            ),
            | Self::InvalidAllocaMaximum => (
                "the third argument must be a constant integer",
                "GNU extension: GCC requires the maximum size of \
                 __builtin_alloca_with_align_and_max to be a constant",
            ),
            | Self::InvalidLongjmpValue => (
                "the value argument must be the integer constant 1",
                "GNU extension: GCC Nonlocal Gotos requires the second argument of \
                 __builtin_longjmp to be the integer constant 1",
            ),
            | Self::StaticChainOperand => (
                "invalid argument to __builtin_call_with_static_chain",
                "GNU extension: GCC Other Builtins: the first operand is a call, the second the \
                 pointer passed as its static chain",
            ),
            | Self::ClearPaddingOperand => (
                "invalid argument to __builtin_clear_padding",
                "GNU extension: GCC Other Builtins requires a pointer to a complete, writable \
                 object whose padding is defined",
            ),
            | Self::InvalidBuiltinProbability => (
                "the probability argument must be a constant from 0 to 1",
                "GNU extension: GCC Other Builtins requires a constant probability in the inclusive range [0, 1] after conversion to double",
            ),
            | Self::InvalidBuiltinAlignment => (
                "the alignment argument must be a positive power-of-two integer constant",
                "GNU extension: GCC Other Builtins requires a constant power-of-two alignment after conversion to size_t; the optional offset may be nonconstant",
            ),
            | Self::InvalidPrefetchReadWrite => (
                "the read/write argument must be an integer constant of 0 or 1",
                "GNU extension: GCC Other Builtins uses 0 for read prefetch and 1 for write prefetch",
            ),
            | Self::InvalidPrefetchLocality => (
                "the locality argument must be an integer constant from 0 to 3",
                "GNU extension: GCC Other Builtins uses locality 0 for no temporal locality through 3 for high temporal locality",
            ),
            | Self::ImplicitLibraryFunction(_) => (
                "implicitly declaring library function",
                "C99 §6.5.2.2p6,p9: calls require compatible function types; §7.1.4p2 permits declaring library functions without their headers",
            ),
            | Self::AtomicBuiltinBitInt => (
                "argument to atomic builtin of type '_BitInt' is not supported",
                "Clang's __atomic builtins refuse bit-precise integers, except \
                 __atomic_test_and_set and __atomic_clear; GCC accepts them",
            ),
            | Self::AtomicOperandBytes => (
                "address argument to atomic builtin must be a pointer to 1,2,4,8 or 16 byte type",
                "the __sync builtins operate on objects of at most 16 bytes, in Clang and GCC",
            ),
            | Self::OverflowBuiltinBitInt => (
                "__builtin_mul_overflow does not support 'signed _BitInt' operands of more \
                 than 128 bits",
                "Clang's __builtin_mul_overflow multiplies at most 128 bits of a signed \
                 _BitInt; GCC accepts any width",
            ),
            | Self::AtomicGenericOperand => (
                "pointer operand of a generic atomic builtin has the wrong size",
                "GCC's generic __atomic builtins take pointers to objects of the size of \
                 the first operand's object, whatever their types",
            ),
            | Self::OverflowBuiltinOperand => (
                "operand of an overflow builtin must have an integer type",
                "GCC's and Clang's overflow builtins compute on integers; C23 §7.20.1p3 \
                 also excludes plain char, bool, bit-precise and enumerated types from \
                 ckd_add, ckd_sub and ckd_mul, which Clang enforces",
            ),
            | Self::OverflowBuiltinResult => (
                "result of an overflow builtin must point to a modifiable integer",
                "GCC's and Clang's overflow builtins store the result through a pointer to a \
                 non-const integer; C23 §7.20.1p3 also excludes plain char, bool, \
                 bit-precise and enumerated types from ckd_add, ckd_sub and ckd_mul, which \
                 Clang enforces",
            ),
            | Self::BitBuiltinNotInteger => (
                "argument must have an integer type",
                "GCC's and Clang's type-generic bit builtins compute on the bits of an \
                 integer operand",
            ),
            | Self::BitBuiltinSigned => (
                "argument must have an unsigned integer type",
                "GCC's and Clang's type-generic bit builtins count the bits of an unsigned \
                 operand; only __builtin_ffsg and __builtin_clrsbg take a signed one",
            ),
            | Self::BitBuiltinUnsigned => (
                "argument must have a signed integer type",
                "GCC's __builtin_ffsg and __builtin_clrsbg take a signed operand",
            ),
            | Self::BitBuiltinBoolOrEnum => (
                "argument must not have a boolean or enumerated type",
                "GCC refuses bool and enumerated operands of its type-generic bit builtins, \
                 and Clang of the __builtin_stdc_* forms other than the rotations",
            ),
            | Self::BitBuiltinFallback => (
                "the result for zero must have type int",
                "the second argument of __builtin_clzg and __builtin_ctzg is an int, after \
                 the integer promotions",
            ),
            | Self::BitBuiltinRotateCount => (
                "the rotation count must have an integer type",
                "GCC and Clang rotate by an integer count of any type, which GCC requires to \
                 be no enumeration",
            ),
            | Self::AtomicOperandSize => (
                "atomic memory operand must have a power-of-two size",
                "Clang's __sync builtins take a _BitInt only of a power-of-two width; GCC \
                 accepts any",
            ),
            | Self::InvalidAtomicOperand => (
                "operand does not satisfy the atomic builtin type contract",
                "Clang C11 atomic builtins and GCC __atomic/__sync builtins: operations require eligible object pointers and compatible value or buffer operands (https://clang.llvm.org/docs/LanguageExtensions.html#c11-atomic-builtins)",
            ),
            | Self::InvalidAtomicOrder | Self::InvalidAtomicFailureOrder => (
                "memory order argument to atomic operation is invalid",
                "Clang/GCC atomic builtins: loads cannot release, stores cannot acquire, and compare-exchange failure cannot release (https://gcc.gnu.org/onlinedocs/gcc/_005f_005fatomic-Builtins.html)",
            ),
            | Self::InvalidGenericSelection => (
                "generic selection requires unique eligible associations and a matching type or default",
                "C11 §6.5.1.1p2: associations name complete non-variably-modified object types; compatible types and defaults cannot be repeated",
            ),
            | Self::InvalidAtomicType => (
                "atomic type requires an eligible complete object type",
                "C11 §6.7.2.4p3 and §6.7.3p3: arrays and functions cannot be atomic; an atomic type specifier also excludes qualified and atomic types",
            ),
            | Self::InvalidChooseCondition => (
                "__builtin_choose_expr requires an integer constant expression",
                "GCC Other Builtins: __builtin_choose_expr selects its second or third operand \
                 using an integer constant expression, preserving the selected type",
            ),
            | Self::UnsupportedInterchangeFloat => (
                "this floating type is not supported on this target",
                "C23 Annex H: _Float128 needs binary128 and _Float64x a format wider than \
                 binary64; this target's long double is binary64 and it has no binary128 type",
            ),
            | Self::UnsupportedFloat16 => (
                "_Float16 is not supported on this target",
                "Clang provides _Float16 only where the target's ABI defines it; WebAssembly's \
                 does not (Clang Language Extensions, \"Half-Precision Floating Point\")",
            ),
            | Self::UnsupportedBFloat16 => (
                "__bf16 is not supported on this target",
                "Clang provides __bf16 only where the target's ABI defines it; WebAssembly's \
                 does not; __fp16, a storage-only type, is available",
            ),
            | Self::ComplexBFloat16 => (
                "'_Complex __bf16' is invalid",
                "GCC and Clang provide __bf16 as a real floating type only",
            ),
            | Self::ComplexFp16 => (
                "'_Complex half' is invalid",
                "Clang Language Extensions: __fp16 is a storage-only real type",
            ),
            | Self::Fp16Parameter => (
                "parameters cannot have __fp16 type; did you forget * ?",
                "Clang Language Extensions: __fp16 is a storage-only type; a pointer to one may \
                 be passed",
            ),
            | Self::Fp16Return => (
                "function return value cannot have __fp16 type; did you forget * ?",
                "Clang Language Extensions: __fp16 is a storage-only type; a pointer to one may \
                 be returned",
            ),
            | Self::UnsupportedFloat128 => (
                "__float128 is not supported on this target",
                "GCC Additional Floating Types: __float128 requires target binary128 support; \
                 Clang rejects it on x86_64-pc-windows-msvc",
            ),
            | Self::UnsupportedDecimal => (
                "decimal floating types are not supported on this target",
                "C23 §6.2.5p13: the decimal floating types are optional; bcc provides them, as \
                 GCC's BID encoding, under the GCC identity on the x86-64 Linux targets",
            ),
            | Self::MixedDecimalOperands(other) => (
                match other {
                    | MixedDecimal::Floating =>
                        "cannot mix operands of decimal floating and other floating types",
                    | MixedDecimal::Complex =>
                        "cannot mix operands of decimal floating and complex types",
                    | MixedDecimal::Vector =>
                        "cannot mix operands of decimal floating and vector types",
                },
                "C23 §6.3.1.8p1: if one operand has decimal floating type, the other shall not \
                 have standard floating, complex, or imaginary type; convert one with a cast",
            ),
            | Self::InvalidVectorAttribute | Self::InvalidVectorElement => (
                "invalid vector attribute",
                "GCC Vector Extensions: vector_size requires an integer or real floating element \
                 and a positive multiple of its size",
            ),
            | Self::InvalidAlignmentAttribute => (
                "invalid alignment attribute",
                "GCC aligned requires a positive integer constant power of two representable by the target",
            ),
            | Self::InvalidStandardAlignment => (
                "invalid alignment specifier",
                "C11 §6.7.5p2-6: alignment requires an eligible object declaration and must be zero or a valid alignment that does not weaken its natural alignment",
            ),
            | Self::UnsupportedScalarStorageOrder => (
                "a typedef that changes the scalar storage order of a structure or union is not \
                 supported: bcc would store its scalars in the other order than GCC's",
                "GCC scalar_storage_order on a typedef makes a variant of the structure or union \
                 type with the given byte order; name the order on the definition instead",
            ),
            | Self::ItaniumLayoutOnMicrosoftAbi => (
                "Itanium-compatible layout for the Microsoft C++ ABI is not yet supported",
                "GCC gcc_struct asks for the System V record layout; Clang implements it only for \
                 targets whose C++ ABI is the Itanium one, not for MSVC targets",
            ),
            | Self::StorageOrderArgumentCount => (
                "wrong number of arguments specified for `scalar_storage_order` attribute",
                "GCC scalar_storage_order takes one argument, \"big-endian\" or \"little-endian\"",
            ),
            | Self::StorageOrderArgument => (
                "attribute `scalar_storage_order` argument must be one of \"big-endian\" or \
                 \"little-endian\"",
                "GCC scalar_storage_order takes one argument, \"big-endian\" or \"little-endian\"",
            ),
            | Self::ReverseStorageAddress => (
                "cannot take address of scalar with reverse storage order",
                "GCC scalar_storage_order: a scalar of a structure or union in the byte order opposite \
                 the target's is read and written through its member, never through a pointer",
            ),
            | Self::ReverseStorageArrayAddress => (
                "address of array with reverse scalar storage order requested",
                "GCC scalar_storage_order: an element read through the pointer is read in the \
                 target's byte order, not the array's",
            ),
            | Self::ReverseStorageAtomic => (
                "cannot access an atomic scalar with reverse storage order",
                "GCC scalar_storage_order: an atomic access takes the address of the scalar, which \
                 GCC refuses for a scalar in reverse storage order",
            ),
            | Self::ReverseStorageExtended => (
                "reverse storage order is not implemented for the x87 extended format",
                "GCC scalar_storage_order: GCC reports \"reverse storage order for XFmode\" as \
                 unimplemented where such a `long double` is read or written",
            ),
            | Self::ReverseStorageFold => (
                "the scalar storage order of an access through this pointer is not supported",
                "GCC scalar_storage_order: GCC reads an element through a pointer into an array in \
                 reverse storage order in reverse order only when it folds the pointer to the \
                 array's address plus a constant, which casts, conditionals, comma and statement \
                 expressions, and offsets that are not integer constants make unknown; subscript \
                 the array instead",
            ),
            | Self::ReverseStorageType => (
                "the type of an array with reverse scalar storage order cannot be inferred",
                "GCC scalar_storage_order: GCC's type of this expression carries the reverse \
                 order to the declared object, which a bcc type does not; name the type instead",
            ),
            | Self::StorageOrderPunning => (
                "type punning toggles scalar storage order",
                "GCC scalar_storage_order: a structure or union member of a union keeps its own \
                 byte order, which differs from the union's",
            ),
            | Self::MisplacedFenvAccess => (
                "'#pragma STDC FENV_ACCESS' can only appear at file scope or at the start of a \
                 compound statement",
                "C99 §7.6.1p2: the pragma shall occur outside external declarations or before \
                 all explicit declarations and statements inside a compound statement",
            ),
            | Self::FenvRoundUnmodelled => (
                "bcc cannot evaluate this constant in the rounding mode '#pragma STDC FENV_ROUND' \
                 sets",
                "it computes with a `__float128`, `_Float16` or `__bf16` value or an integer \
                 wider than 64 bits, which bcc evaluates during translation only to nearest; \
                 C23 §7.6.2p4 requires the constant mode",
            ),
            | Self::MisplacedFenvRound => (
                "'#pragma STDC FENV_ROUND' can only appear at file scope or at the start of a \
                 compound statement",
                "C23 §7.6.2p2: the pragma shall occur outside external declarations or before \
                 all explicit declarations and statements inside a compound statement",
            ),
            | Self::StorageOrderConversion => (
                "pointer conversion between types with incompatible scalar storage order",
                "GCC scalar_storage_order: an access through the converted pointer reads scalars \
                 in the other byte order",
            ),
            | Self::ExcessiveAlignment => (
                "requested alignment exceeds maximum 268435456",
                "GCC aligned and C11 §6.7.5 alignment requests: GCC rejects an alignment above \
                 2^28 bytes, the most an object file section can carry on its targets",
            ),
            | Self::InvalidModeAttribute => (
                "invalid mode attribute",
                "GCC mode requires an eligible scalar type and a supported scalar machine mode",
            ),
            | Self::EnumeratorBeyondInt128 => (
                "an enumerator above the signed 128-bit range is not supported",
                "GCC's mode(TI) enumeration may be unsigned and hold it; bcc's enumeration \
                 ranges are signed 128-bit, so it refuses the value rather than truncate it",
            ),
            | Self::EnumModeTooSmall => (
                "specified mode too small for enumerated values",
                "GCC mode on an enumeration gives it the integer type of that width, which must \
                 hold every enumerator's value",
            ),
            | Self::UselessAlignment | Self::UselessGccAlignment => (
                "alignment specifier ignored",
                "C11 §6.7.5p2: an alignment specifier aligns the objects a declaration declares; \
                 a declaration of only a structure, union or enumeration tag declares none",
            ),
            | Self::IgnoredTransparentUnion => (
                "transparent_union attribute ignored",
                "GNU transparent_union applies to a union definition with at least one member, a \
                 first member of neither floating nor vector type, and every member of the first \
                 member's size and at most its alignment",
            ),
            | Self::TransparentUnionNotUnion => (
                "'transparent_union' attribute only applies to unions",
                "GNU transparent_union is a type attribute of a union; it is ignored on objects, \
                 functions, parameters, members, structures and other types",
            ),
            | Self::TransparentUnionNotDefinition => (
                "transparent_union attribute can only be applied to a union definition; \
                 attribute ignored",
                "GNU transparent_union applies to a union where its members are defined",
            ),
            | Self::TransparentUnionPlacement(kind) => (
                match kind {
                    | super::types::TagKind::Struct =>
                        "attribute 'transparent_union' is ignored, place it after \"struct\" to \
                         apply attribute to type declaration",
                    | super::types::TagKind::Union =>
                        "attribute 'transparent_union' is ignored, place it after \"union\" to \
                         apply attribute to type declaration",
                    | super::types::TagKind::Enum =>
                        "attribute 'transparent_union' is ignored, place it after \"enum\" to \
                         apply attribute to type declaration",
                },
                "GNU attribute syntax: in a declaration that declares only a tag, an attribute \
                 among its declaration specifiers applies to no declarator; write it after the \
                 keyword or after the closing brace of the definition",
            ),
            | Self::InvalidVectorOperand => (
                "invalid vector operation",
                "Clang Language Extensions: vector operators require valid element types and \
                 matching widths; scalar operands must convert without truncation",
            ),
            | Self::InvalidVectorBuiltin => (
                "invalid vector builtin",
                "Clang Language Extensions: shufflevector requires matching vectors and constant \
                 indices; convertvector requires equal lane counts",
            ),
            | Self::InvalidAsm(fault) => fault.explanation(),
            | Self::InvalidInference(fault) => fault.explanation(),
            | Self::InvalidConstexpr(fault) => fault.explanation(),
            | Self::Hardbool(fault) => fault.explanation(),
            | Self::InvalidMachineEntry(fault) => fault.explanation(),
            | Self::ExcessiveRegsave(true) => (
                "interrupt service routine should only call a function with attribute \
                 'no_caller_saved_registers' or be compiled with '-mgeneral-regs-only'",
                "Clang -Wexcessive-regsave: the handler saves every register the callee may change",
            ),
            | Self::ExcessiveRegsave(false) => (
                "function with attribute 'no_caller_saved_registers' should only call a function \
                 with attribute 'no_caller_saved_registers' or be compiled with \
                 '-mgeneral-regs-only'",
                "Clang -Wexcessive-regsave: the caller saves every register the callee may change",
            ),
            | Self::ImmediateOutOfRange { .. } => (
                "argument value is outside the valid range",
                "Clang x86 intrinsics: the immediate operand must lie in the builtin's \
                 permitted range",
            ),
            | Self::GccImmediate(message) => (
                message,
                "GCC x86 built-in functions: the immediate operand must lie in the limits GCC \
                 checks when it expands the call",
            ),
            | Self::ScaleImmediate => (
                "scale argument must be 1, 2, 4, or 8",
                "Clang x86 intrinsics: a gather's or scatter's scale is 1, 2, 4 or 8",
            ),
            | Self::RoundingImmediate => (
                "invalid rounding argument",
                "Clang x86 intrinsics: an embedded rounding operand is \
                 _MM_FROUND_CUR_DIRECTION or a direction with _MM_FROUND_NO_EXC",
            ),
            | Self::InvalidImmediate => (
                "invalid intrinsic immediate operand",
                "Clang x86 intrinsics: the immediate operand must be an integer constant \
                 expression in the builtin's permitted range",
            ),
            | Self::InvalidFunctionDefinition => (
                "definition requires a function declarator",
                "C99 §6.9.1p2: the function type must be specified by the declarator, not solely \
                 by a typedef",
            ),
            | Self::FunctionDefinitionStorage => (
                "invalid storage class in function definition",
                "C99 §6.9.1p4: a function definition permits only extern or static storage-class \
                 specifiers",
            ),
            | Self::InvalidRegisterName => (
                "invalid register name for the register variable",
                "GNU local register variables: the assembler label names an x86-64 register, \
                 such as `rdi` or `r8`",
            ),
            | Self::UnknownRegisterName => (
                "unknown register name in asm",
                "GNU local register variables: the assembler label names an x86-64 register, \
                 such as `rdi` or `r8d`",
            ),
            | Self::InaccessibleRegister => (
                "the register specified for the variable cannot be accessed by the current target",
                "x86-64 without APX or AVX-512 has no such register",
            ),
            | Self::RegisterNotGeneral => (
                "the register specified for the variable is not general enough to be used as a \
                 register variable",
                "GNU local register variables: the flags hold no variable",
            ),
            | Self::RegisterUnsuitableType => (
                "register specified for the variable isn't suitable for data type",
                "GNU local register variables: %xmm16-%xmm31 hold a 16- or 32-byte value only \
                 with AVX-512VL",
            ),
            | Self::GlobalRegisterInitializer => (
                "global register variable has initial value",
                "GNU global register variables: the variable is the register, which nothing \
                 initializes before the program starts",
            ),
            | Self::GlobalRegisterStack => (
                "stack register used for global register variable",
                "GNU global register variables: the x87 registers form a stack and hold no \
                 variable",
            ),
            | Self::GlobalRegisterCallClobbered => (
                "call-clobbered register used for global register variable",
                "GNU global register variables: a function compiled without the declaration may \
                 change a register its calling convention does not preserve",
            ),
            | Self::GlobalRegisterShared => (
                "register used for multiple global register variables",
                "GNU global register variables: the variables are one register and share its \
                 value",
            ),
            | Self::GlobalRegisterUnsuitable => (
                "register unsuitable for global register variables on this target",
                "Clang takes only a register the target never allocates: `rsp`, `esp`, `rbp` or \
                 `ebp` on x86-64",
            ),
            | Self::GlobalRegisterType => (
                "unsupported type for named register variable",
                "Clang: a global register variable is an integer or a pointer",
            ),
            | Self::GlobalRegisterSize => (
                "size of register does not match variable size",
                "Clang: a global register variable has the size of its register",
            ),
            | Self::NestedFunctionInParameter => (
                "a nested function defined in a parameter declaration is not supported",
                "GCC Nested Functions: GCC accepts a definition in a statement expression of a \
                 parameter's declaration; bcc refuses it",
            ),
            | Self::NestedFunctionStorage => (
                "invalid storage class in nested function definition",
                "C99 §6.7.1p5: a function declared in a block has no explicit storage class other \
                 than extern; GCC also rejects extern on a nested definition, which has no linkage",
            ),
            | Self::IncompleteFunctionReturn => (
                "function definition requires a complete return object type",
                "C99 §6.9.1p3: a function returns void or an object type other than an array; its \
                 body requires a complete result type",
            ),
            | Self::InvalidDefinitionParameterList => (
                "invalid function definition parameter list",
                "C99 §6.9.1p5-6: prototype definitions have no declaration list; identifier-list \
                 declarations name only listed parameters, with no initializers",
            ),
            | Self::UnnamedDefinitionParameter => (
                "function definition parameter requires a name",
                "C99 §6.9.1p5: each prototype-definition parameter includes an identifier, except \
                 the sole void parameter",
            ),
            | Self::IncompleteDefinitionParameter => (
                "function definition parameter has incomplete type",
                "C99 §6.7.5.3p4: after adjustment, each prototype-definition parameter has \
                 complete object type",
            ),
            | Self::DefinitionStarArray => (
                "star array bound is not permitted in a function definition",
                "C99 §6.7.5.2p4: an unspecified variable-length array bound written as [*] is \
                 restricted to prototype scope",
            ),
            | Self::ValueWarning(
                crate::configuration::DiagnosticGroup::ReturnLocalAddr
                | crate::configuration::DiagnosticGroup::ReturnStackAddress,
            ) => (
                "returned address of a local",
                "C99 §6.2.4p2: an automatic object's lifetime ends with its block, so the \
                 returned pointer is indeterminate",
            ),
            | Self::ValueWarning(
                crate::configuration::DiagnosticGroup::ImplicitConstIntFloatConversion,
            ) => (
                "constant rounded by conversion to a floating type",
                "C99 §6.3.1.4p2: an integer the floating type cannot represent exactly becomes \
                 a nearby value it can",
            ),
            | Self::ValueWarning(crate::configuration::DiagnosticGroup::Assume) => (
                "assumption ignored",
                "MSVC extension: Microsoft Learn, \"__assume\", and Clang's \
                 `__builtin_assume`: an assumption is never evaluated, so one with side \
                 effects promises nothing",
            ),
            | Self::ValueWarning(crate::configuration::DiagnosticGroup::GccAttributes) => (
                "`hardbool` pattern changed by conversion",
                "GCC hardbool: each pattern is converted to the type that holds it, the \
                 attribute's integer type or a narrower bit-field's",
            ),
            | Self::ValueWarning(_) => (
                "constant changed by conversion",
                "C99 §6.3.1.3p3: converting a value the new type cannot represent gives an \
                 implementation-defined result",
            ),
            | Self::Uninitialized(_) => (
                "variable read before it is initialized",
                "C99 §6.2.4p5 and §6.7.8p10: an automatic object without an initializer has an \
                 indeterminate value until something is stored in it",
            ),
            | Self::TypeLimits(_) => (
                "comparison decided by type",
                "C99 §6.5.8p6: the result is the same for every value the operand's type can hold",
            ),
            | Self::ShadowOrBody(_) => (
                "hidden declaration or empty body",
                "C99 §6.2.1p4 hides an outer declaration in an inner scope, and §6.8.3p3 makes \
                 a lone semicolon a statement",
            ),
            | Self::Parentheses(_) => (
                "suspicious grouping",
                "C99 §6.5p3: the grammar groups these operators as written, whatever the \
                 spacing suggests",
            ),
            | Self::KnrPromotedParameter => (
                "K&R parameter type",
                "C99 §6.7.5.3p15: a parameter an identifier list declares is compatible with a \
                 prototype's only after the default argument promotions",
            ),
            | Self::CallArgumentCount => (
                "argument count",
                "C99 §6.5.2.2p6: a call without a prototype whose arguments do not match the \
                 definition's parameters in number has undefined behavior",
            ),
            | Self::Nonnull(crate::configuration::DiagnosticGroup::Nonnull, _) => (
                "null argument for a nonnull parameter",
                "GNU nonnull: the function may assume the argument is not a null pointer",
            ),
            | Self::Nonnull(..) => (
                "pointer that is never null",
                "C99 §6.3.2.3p3: a null pointer compares unequal to a pointer to any object or \
                 function, and a nonnull parameter or result is assumed never to be null",
            ),
            | Self::DeprecatedNonPrototype => (
                "function without a prototype",
                "C99 §6.11.6-§6.11.7: empty parentheses in a function declarator and \
                 identifier lists in a definition are obsolescent; C23 removes both",
            ),
            | Self::SwitchCases(_) => (
                "switch cases",
                "C99 §6.8.4.2p5: a value no case matches goes to default, or past the switch",
            ),
            | Self::Fallthrough(crate::configuration::DiagnosticGroup::FallthroughPlacement)
            | Self::FallthroughPlacement => (
                "misplaced fallthrough statement",
                "C23 §6.7.13.6p1: the next block item after a fallthrough declaration shall be \
                 a case label or default label of the enclosing switch statement",
            ),
            | Self::GccStatementAttributes => (
                "attributes before a statement",
                "GCC 14: GNU attributes at the start of a block item belong to a declaration; \
                 only a null statement (`__attribute__((fallthrough));`) takes them",
            ),
            | Self::MustTail => (
                "impossible tail call",
                "Clang: a 'musttail' attribute applies to a return of a call whose callee has the \
                 caller's signature, so that the call can reuse the caller's frame",
            ),
            | Self::Fallthrough(_) => (
                "implicit fallthrough",
                "C99 §6.8.4.2: a case label does not end the statements before it, so control \
                 continues into the next one",
            ),
            | Self::ReturnFlow(_) | Self::ClReturnFlow { .. } => (
                "control reaches the end of the function",
                "C99 §6.9.1p12: the value of a call is undefined if it is used after control \
                 reaches the closing brace",
            ),
            | Self::ClDivideByZero => (
                "integer constant divided by zero",
                "C99 §6.5.5p5: the result of dividing by zero is undefined",
            ),
            | Self::ClError(_) => (
                "constraint violation",
                "C99 §5.1.1.3p1: a violated constraint requires a diagnostic",
            ),
            | Self::Prototype(..) => (
                "function without a prototype",
                "C99 §6.11.6: function declarators with empty parentheses are an obsolescent \
                 feature",
            ),
            | Self::StringPlusInt => (
                "string plus an integer",
                "C99 §6.5.6p8: adding an integer to a string literal's pointer moves the pointer",
            ),
            | Self::IncompatibleImplicitBuiltin => (
                "implicit declaration of a library function of another type",
                "C99 §6.5.2.2p6: a call through a type incompatible with the function's \
                 definition is undefined",
            ),
            | Self::CastQual => (
                "cast drops a qualifier",
                "C99 §6.7.3p5: modifying a const object through a non-const lvalue is \
                 undefined",
            ),
            | Self::SignCompare | Self::SignCompareEquality => (
                "comparison of integers of different signs",
                "C99 §6.3.1.8p1: the usual arithmetic conversions make the signed operand \
                 unsigned, so a negative value compares as a large one",
            ),
            | Self::FormatAttribute | Self::FormatAttributeCount(_) => (
                "invalid format attribute",
                "GNU format attribute: the format operand must name a character pointer \
                 parameter, and the first data operand `...` or zero",
            ),
            | Self::Format(..) => (
                "format string does not match its arguments",
                "C99 §7.19.6.1p9 and §7.19.6.2p13: a conversion specification that is invalid, \
                 or whose argument does not have the correct type, has undefined behavior",
            ),
            | Self::MissingFieldInitializer => (
                "missing field initializer",
                "C99 §6.7.8p21: members with no initializer in a brace-enclosed list are \
                 initialized as if they had static storage duration",
            ),
            | Self::BoolOperation(rule) => (
                rule.words(),
                "C99 §6.5.3.3p4: `~` complements each bit, so it makes 0 and 1 two values that \
                 are both true",
            ),
            | Self::Unused(rule) => (
                rule.words().0,
                "C99 §5.1.1.3p1: a conforming program may do this; this warning identifies code \
                 that likely does not do what was meant",
            ),
            | Self::Main(rule) => (
                rule.words(),
                "C99 §5.1.2.2.1p1: hosted main returns int and accepts no parameters or int and \
                 char **, or an implementation-defined form",
            ),
            | Self::IncompleteInternalTentative => (
                "internal tentative definition has incomplete type",
                "C99 §6.9.2p3: a tentative definition with internal linkage shall not have an \
                 incomplete type",
            ),
            | Self::DuplicateDefinition => (
                "identifier is defined more than once",
                "C99 §6.9p3,p5: an identifier with linkage has at most one external definition in \
                 a translation unit",
            ),
            | Self::TentativeArrayAssumedOne => (
                "tentative array definition is assumed to have one element",
                "C99 §6.9.2p2: an incomplete tentative array without an external definition is \
                 completed at translation-unit end (see example 2)",
            ),
            | Self::IncompleteTentativeDefinition => (
                "tentative definition remains incomplete",
                "C99 §6.9.2p2: a tentative definition without an external definition behaves as a \
                 zero-initialized file-scope definition",
            ),
            | Self::UndefinedInternal(_) => (
                "used internal identifier has no definition",
                "C99 §6.9p3: an internal-linkage identifier used outside a constant sizeof \
                 operand has exactly one definition in the translation unit",
            ),
            | Self::UnusedStaticFunction => (
                "static function is declared but never defined",
                "C99 §6.9p3: an unused internal function declaration need not be defined; this \
                 warning identifies a likely missing body",
            ),
            | Self::InlineInternalReference => (
                "inline definition references an internal-linkage identifier",
                "C99 §6.7.4p3: an inline definition with external linkage contains no reference \
                 to an identifier with internal linkage",
            ),
            | Self::InlineStaticObject => (
                "inline definition defines a modifiable static-storage object",
                "C99 §6.7.4p3: an inline definition with external linkage contains no definition \
                 of a modifiable object with static storage duration",
            ),
            | Self::VoidReturnMismatch => (
                "void function returns an expression",
                "C99 §6.8.6.4p1: a return statement with an expression shall not appear in a \
                 function returning void",
            ),
            | Self::ReturnMismatch => (
                "non-void function returns without a value",
                "C99 §6.8.6.4p1: a return statement without an expression shall only appear in a \
                 function returning void; C89 permitted it",
            ),
            | Self::ImplicitFunctionDeclaration => (
                "implicit declaration of function",
                "C99 §6.5.1p2: an identifier is a primary expression only if it is declared; C89 \
                 §3.3.2.2 declared an undeclared called identifier as `extern int f();`",
            ),
            | Self::ImplicitInt => (
                "type specifier missing, defaults to `int`",
                "C99 §6.7.2p2: each declaration gives at least one type specifier; C89 defaulted \
                 to `int`",
            ),
            | Self::ImplicitIntTypeName => (
                "type specifier missing in a parameter, defaults to `int`",
                "C99 §6.7.2p2: each declaration gives at least one type specifier; C89 defaulted \
                 to `int`",
            ),
            | Self::ImplicitIntReturn => (
                "return type defaults to `int`",
                "C99 §6.7.2p2: each declaration gives at least one type specifier; C89 defaulted \
                 to `int`",
            ),
            | Self::ImplicitIntParameter => (
                "parameter was not declared, defaults to `int`",
                "C99 §6.9.1p6: every identifier in the identifier list shall be declared; C89 \
                 defaulted to `int`",
            ),
            | Self::TypeSpecifierRequired => (
                "a type specifier is required for all declarations",
                "C23 §6.7.3.1p2: each declaration gives at least one type specifier unless its \
                 type is inferred",
            ),
            | Self::IdentifierListDeclaration => (
                "a parameter list without types is only allowed in a function definition",
                "C99 §6.7.5.3p3: an identifier list in a function declarator that is not part of \
                 a definition shall be empty",
            ),
            | Self::DeclarationMissingParameterType => (
                "parameter names without types in a function declaration",
                "C99 §6.7.5.3p3: an identifier list in a function declarator that is not part of \
                 a definition shall be empty",
            ),
            | Self::InvalidReturnConversion => (
                "return expression cannot be converted to the function result type",
                "C99 §6.8.6.4p3: the return expression is converted as if assigned to an object \
                 with the function return type",
            ),
            | Self::InvalidForDeclaration => (
                "for initializer declaration permits only automatic objects",
                "C99 §6.8.5p3: the declaration part of a for statement declares only objects with \
                 auto or register storage",
            ),
            | Self::DuplicateLabel => (
                "label is defined more than once",
                "C99 §6.8.1p3: labels occupy a function-wide namespace and each label is unique \
                 within its function",
            ),
            | Self::UndefinedLabel => (
                "goto target label is not defined",
                "C99 §6.8.6.1p1: a goto identifier names a label somewhere in the enclosing \
                 function",
            ),
            | Self::DuplicateLocalLabel => (
                "local label is declared more than once in the same scope",
                "GNU local labels require distinct declarations in a scope; C99 §6.2.1p3 gives \
                 ordinary labels function scope",
            ),
            | Self::UndefinedLocalLabel => (
                "declared local label is not defined",
                "GNU local-label declarations require a definition even without a goto; C99 \
                 §6.2.1p3 declares ordinary labels by their definitions",
            ),
            | Self::JumpIntoStatementExpression | Self::SwitchIntoStatementExpression => Self::statement_expression_explanation(self == Self::JumpIntoStatementExpression),
            | Self::JumpIntoVariableScope => (
                "goto enters the scope of a variably modified identifier",
                "C99 §6.8.6.1p1: a goto cannot jump from outside the scope of a variably modified \
                 identifier to inside that scope",
            ),
            | Self::IndirectJumpIntoVariableScope => (
                "computed goto can enter the scope of a variably modified identifier at its \
                 possible target",
                "C99 §6.8.6.1p1: a goto cannot jump from outside the scope of a variably modified \
                 identifier to inside that scope; GCC Labels as Values: a computed goto may reach \
                 every label whose address is taken",
            ),
            | Self::IndirectJumpIntoStatementExpression => (
                "computed goto can enter a statement expression at its possible target",
                "GCC Statement Exprs: jumping into a statement expression with a computed goto is \
                 undefined; GCC Labels as Values: a computed goto may reach every label whose \
                 address is taken",
            ),
            | Self::IndirectGotoWithoutLabels => (
                "computed goto in a function without label addresses",
                "GCC Labels as Values: a computed goto may only jump to a label of its own \
                 function whose address is taken with `&&`",
            ),
            | Self::InvalidComputedGoto => (
                "computed goto operand is not a pointer",
                "GCC Labels as Values: `goto *expression` converts the operand to `const void *` \
                 as C99 §6.5.16.1p1 simple assignment does",
            ),
            | Self::LabelAddressOutsideFunction => (
                "label address outside a function body",
                "GCC Labels as Values: `&&label` names a label of the function that contains it",
            ),
            | Self::SwitchIntoVariableScope => (
                "switch dispatch enters the scope of a variably modified identifier",
                "C99 §6.8.4.2p2: the entire switch is within the scope of every variably modified \
                 identifier whose scope contains a case or default label",
            ),
            | Self::JumpIntoSehBlock => (
                "cannot jump from this goto statement to its label",
                "Microsoft Learn \"Compiler Error C2705\": a jump cannot enter a __try, __except \
                 or __finally block, only leave it",
            ),
            | Self::SwitchIntoSehBlock => (
                "cannot jump from switch statement to this case label",
                "Microsoft Learn \"Compiler Error C2705\": switch dispatch cannot enter a __try, \
                 __except or __finally block",
            ),
            | Self::IndirectJumpSehBlock => (
                "cannot jump from this indirect goto statement to one of its possible targets",
                "Clang: a computed goto can neither enter nor leave a __try, __except or \
                 __finally block; GCC Labels as Values: it may reach every label whose address is \
                 taken",
            ),
            | Self::JumpOutOfFinally => (
                "jump out of __finally block has undefined behavior",
                "Microsoft Learn \"try-finally statement\": a termination handler that an \
                 exception runs must not leave its block by a jump",
            ),
            | Self::LeaveOutsideTry => (
                "'__leave' statement not in __try block",
                "Microsoft Learn \"try-except statement\": __leave ends the innermost __try \
                 block, so it appears only inside one",
            ),
            | Self::CaseOutsideSwitch => (
                "case or default label is outside a switch",
                "C99 §6.8.1p2: a case or default label appears only within a switch statement",
            ),
            | Self::EmptyCaseRange => (
                "case range is empty after conversion",
                "C99 §6.8.4.2p3: GNU extension: inclusive case ranges with a lower value greater \
                 than the upper value match nothing",
            ),
            | Self::BreakOutsideLoopOrSwitch => (
                "break is outside an iteration or switch statement",
                "C99 §6.8.6.3p1: a break statement appears only in or as a loop or switch body",
            ),
            | Self::ContinueOutsideLoop => (
                "continue is outside an iteration statement",
                "C99 §6.8.6.2p1: a continue statement appears only in or as a loop body",
            ),
            | Self::NamedJump(fault) => fault.explanation(),
            | Self::DuplicateCase => (
                "case values overlap after conversion",
                "C99 §6.8.4.2p3: case constants are converted to the promoted switch type and no \
                 two case values may be equal",
            ),
            | Self::UndeclaredIdentifier | Self::UndeclaredOutsideFunction => (
                "identifier has no visible declaration",
                "C99 §6.5.1p2: an identifier expression designates a declared object, function or \
                 enumeration constant",
            ),
            | Self::PredefinedOutsideFunction => (
                "predefined identifier is only valid inside function",
                "C99 §6.4.2.2p1: __func__ names the enclosing function; GCC and Clang extend this \
                 to __FUNCTION__ and __PRETTY_FUNCTION__ and use an empty or `top level` string \
                 outside one",
            ),
            | Self::InvalidAddressOperand => (
                "address operator requires an addressable object or function",
                "C99 §6.5.3.2p1: the operand is a function designator, subscript, indirection, or \
                 a non-register, non-bit-field lvalue",
            ),
            | Self::InvalidUnaryOperand => (
                "invalid operand type for unary operator",
                "C99 §6.5.3p1: unary operators require their specified arithmetic, scalar or \
                 pointer operands",
            ),
            | Self::ExpectedModifiableLvalue => (
                "operator requires a modifiable lvalue",
                "C99 §6.5.16p2: assignment and increment operators require a modifiable lvalue",
            ),
            | Self::ReadOnlyLocation => (
                "assignment of read-only location",
                "C99 §6.5.16p2: assignment and increment operators require a modifiable lvalue; \
                 TCC writes the object anyway",
            ),
            | Self::InvalidSubscript => (
                "subscript requires an integer and a pointer to complete object type",
                "C99 §6.5.2.1p1: one operand is integer and the other points to a complete object \
                 type",
            ),
            | Self::InvalidArithmeticOperands => (
                "multiplicative operator requires arithmetic operands",
                "C99 §6.5.5p2: multiplicative operators require arithmetic operands; remainder \
                 requires integers",
            ),
            | Self::InvalidAdditiveOperands => (
                "invalid operand types for pointer or arithmetic addition",
                "C99 §6.5.6p2-3: addition and subtraction require arithmetic operands or the \
                 specified complete-object pointer combinations",
            ),
            | Self::InvalidIntegerOperands => (
                "operator requires integer operands",
                "C99 §6.5.7p2: shift and bitwise operators require integer operands",
            ),
            | Self::InvalidLogicalOperands => (
                "logical operator requires scalar operands",
                "C99 §6.5.13p2: both operands of a logical operator have scalar type",
            ),
            | Self::InvalidComparisonOperands => (
                "invalid operand types for comparison",
                "C99 §6.5.8p2: comparisons require the specified arithmetic or compatible pointer \
                 operands",
            ),
            | Self::InvalidConditionalOperands => (
                "invalid operand types for conditional operator",
                "C99 §6.5.15p2-3: the condition is scalar and the alternatives have compatible \
                 arithmetic, aggregate, void or pointer types",
            ),
            | Self::InvalidAssignment => (
                "incompatible assignment conversion",
                "C99 §6.5.16.1p1: assignment requires compatible values and cannot discard \
                 pointer-target qualifiers",
            ),
            | Self::InvalidCast => (
                "invalid operand or target type for cast",
                "C99 §6.5.4p2-4: casts require scalar operands and targets except conversion to \
                 void; floating and pointer types cannot be interconverted",
            ),
            | Self::InvalidSizeof => (
                "size query requires a complete object type and no bit-field",
                "C99 §6.5.3.4p1: sizeof cannot be applied to function, incomplete or bit-field \
                 types",
            ),
            | Self::IncompleteValue => (
                "value of an object requires a complete type",
                "C99 §6.3.2.1p2: an lvalue of incomplete non-array type has no value to convert to",
            ),
            | Self::VoidValueUsed => (
                "a void expression has no value to use",
                "C99 §6.3.2.2p1: the nonexistent value of a void expression shall not be used in \
                 any way, and no conversion other than to void applies to it",
            ),
            | Self::IncompleteMemberAccess => (
                "member access requires a complete structure or union",
                "C99 §6.5.2.3p1-2: member access names a member of a structure or union, which an \
                 incomplete type does not yet declare",
            ),
            | Self::InvalidMemberAccess => (
                "member access requires a declared record member",
                "C99 §6.5.2.3p1-2: member access names a member of the designated structure or \
                 union",
            ),
            | Self::InvalidCall => (
                "call requires a function pointer returning void or complete object type",
                "C99 §6.5.2.2p1: the called expression points to a function with a valid return \
                 type",
            ),
            | Self::SelectAnySubject => (
                "'selectany' can only be applied to data items with external linkage",
                "Clang: Microsoft's `selectany` lets several translation units define one \
                 external object",
            ),
            | Self::CpuBuiltinNotLiteral => (
                "expression is not a string literal",
                "GCC \"x86 Built-in Functions\": the feature or processor is named by a string \
                 literal",
            ),
            | Self::CpuBuiltinParameter => (
                "parameter to builtin not valid",
                "GCC \"x86 Built-in Functions\" lists the names",
            ),
            | Self::CpuNameUnknown => (
                "invalid cpu name for builtin",
                "Clang: `__builtin_cpu_is` takes the names in LLVM's `X86TargetParser.def`",
            ),
            | Self::CpuFeatureUnknown => (
                "invalid cpu feature string for builtin",
                "Clang: `__builtin_cpu_supports` of an unknown feature answers 0",
            ),
            | Self::CpuBuiltinTarget => (
                "builtin is not supported on this target",
                "Clang: runtime processor detection reads x86's `__cpu_model`",
            ),
            | Self::AnnotationArgument => (
                "argument to `__annotation` must be a wide string literal",
                "Clang: Microsoft's `__annotation` records wide strings in the debug \
                 information",
            ),
            | Self::InvalidArgumentCount => (
                "function call has the wrong number of arguments",
                "C99 §6.5.2.2p2: a prototype fixes the required arguments; only an ellipsis \
                 permits additional arguments",
            ),
            | Self::TooFewArguments => (
                "function call has too few arguments",
                "C99 §6.5.2.2p2: a call passes an argument for every parameter of the prototype",
            ),
            | Self::TooManyArguments => (
                "function call has too many arguments",
                "C99 §6.5.2.2p2: a prototype fixes the required arguments; only an ellipsis \
                 permits additional arguments",
            ),
            | Self::InvalidArgumentType => (
                "function argument cannot be converted to its parameter type",
                "C99 §6.5.2.2p2: each argument has a type assignable to its corresponding \
                 parameter",
            ),
            | Self::InvalidCompoundLiteral => (
                "compound literal requires a non-variable object type",
                "C99 §6.5.2.5p1: a compound literal specifies an object type or an array of \
                 unknown size, not a variable-length array",
            ),
            | Self::RegisterArrayAddress => (
                "address of a register array requested",
                "C99 §6.3.2.1p3: converting an array of register storage to a pointer is \
                 undefined; GCC and Clang reject it",
            ),
            | Self::LiteralStorageClass => (
                "storage-class specifier in a compound literal",
                "C23 §6.5.3.6p4: a compound literal takes `constexpr`, `register`, `static` or \
                 `thread_local`, which Clang 23 does not parse",
            ),
            | Self::InvalidCondition => (
                "condition requires scalar type",
                "C99 §6.8.4.1p1: selection and iteration conditions have scalar type",
            ),
            | Self::InvalidSwitchExpression => (
                "switch controlling expression requires integer type",
                "C99 §6.8.4.2p1: the controlling expression of a switch has integer type",
            ),
            | Self::FailedAssertion => (
                "static assertion failed",
                "C11 §6.7.10p2-3: the assertion requires a nonzero integer constant expression",
            ),
            | Self::NonConstantArrayInitializer => (
                "array initialized from non-constant array expression",
                "C99 §6.7.8p16: an array is initialized by a braced list; GCC also accepts a \
                 compound literal of its type for static storage, Clang one without side effects",
            ),
            | Self::InvalidInitializer => (
                "initializer cannot initialize this object",
                "C99 §6.7.8p2-3: initialization requires an appropriate complete object or \
                 incomplete array and compatible scalar values",
            ),
            | Self::ExcessInitializer => (
                "excess initializer for the current object",
                "C99 §6.7.8p2: an initializer shall not provide a value for an object outside the \
                 initialized entity",
            ),
            | Self::ExcessElements(object) => (
                match object {
                    | InitializedObject::Array => "excess elements in array initializer",
                    | InitializedObject::Struct => "excess elements in struct initializer",
                    | InitializedObject::Union => "excess elements in union initializer",
                    | InitializedObject::Vector => "excess elements in vector initializer",
                    | InitializedObject::Scalar => "excess elements in scalar initializer",
                },
                "C99 §6.7.8p2: an initializer shall not provide a value for an object outside the \
                 initialized entity; the element is dropped without being evaluated",
            ),
            | Self::ExcessCharArray => (
                "excess elements in char array initializer",
                "C99 §6.7.8p14 and p2: a string initializes the whole array, so nothing after it \
                 in the braces has an object to initialize",
            ),
            | Self::FlexibleArrayInitializer => (
                "initialization of flexible array member is not allowed",
                "C99 §6.7.2.1p16, §6.7.8p2: a flexible array member has no elements; as a GNU \
                 extension only an object with static storage duration may give the flexible \
                 array member of its own structure elements",
            ),
            | Self::FlexibleArrayBraces => (
                "flexible array requires brace-enclosed initializer",
                "C99 §6.7.8p16: an array is initialized by a brace-enclosed list; as in GCC and \
                 Clang, a designated flexible array member takes a list or a string literal, \
                 never a brace-elided element",
            ),
            | Self::FlexibleArrayDesignator => (
                "designator into flexible array member subobject",
                "GNU flexible array member initialization: as in GCC and Clang, a designator may \
                 name the flexible array member but not an element or member inside it",
            ),
            | Self::InitializerOverride => (
                "initializer overrides prior initialization of this subobject",
                "C99 §6.7.8p19: each initializer for a subobject overrides any previously listed \
                 initializer for the same subobject",
            ),
            | Self::PartialInitializerOverride => (
                "initializer partially overrides prior initialization of this subobject",
                "C99 §6.7.8p19: each initializer for a subobject overrides any previously listed \
                 initializer for the same subobject, here part of one an expression initialized",
            ),
            | Self::InvalidDesignator => (
                "designator does not identify an available subobject",
                "C99 §6.7.8p6-7: array indices are nonnegative integer constants within bounds \
                 and field designators name record members",
            ),
            | Self::NonConstantInitializer => (
                "static-storage initializer requires a constant expression",
                "C99 §6.7.8p4: every expression in an initializer for an object of static storage \
                 duration is constant or a string literal",
            ),
            | Self::QualifiedFunction => (
                "qualifiers on a function type are ignored",
                "C99 §6.7.3p8: qualifying a function type has undefined behavior",
            ),
            | Self::IncompleteObject => (
                "object requires a complete type",
                "C99 §6.7p7: an object with no linkage has complete type by the end of its \
                 declarator or initializer",
            ),
            | Self::UnknownTypedef => (
                "typedef name has no visible type binding",
                "C99 §6.7.7: a typedef name denotes its declared type",
            ),
            | Self::InvalidVaList => (
                "varargs builtin requires a modifiable va_list operand",
                "C99 §7.15p3: ap is an object of type va_list",
            ),
            | Self::InvalidVaArgType => (
                "va_arg requires a complete object type",
                "C99 §7.15.1.1p2: type permits a pointer to an object of that type",
            ),
            | Self::VaStartOutsideVariadic => (
                "va_start requires a variadic function",
                "C99 §7.15.1.4p4: parmN is the parameter immediately before the ellipsis",
            ),
            | Self::InvalidOffsetof => (
                "offsetof requires a valid non-bit-field member path",
                "C99 §7.17p3: offsetof designates a member of the specified structure type; \
                 bit-fields have undefined behavior",
            ),
            | Self::InvalidStorage => (
                "auto and register are not permitted at file scope",
                "C99 §6.9p2: an external declaration has no auto or register storage class",
            ),
            | Self::InvalidFunctionStorage => (
                "block-scope function declaration has a storage class other than extern",
                "C99 §6.7.1p5: a function declared in a block has no explicit storage class other \
                 than extern",
            ),
            | Self::ThreadLocalFunction => (
                "thread storage duration applies only to objects",
                "C11 §6.7.1p4: `_Thread_local` does not appear in the declaration specifiers of \
                 a function declaration",
            ),
            | Self::ThreadLocalBlockScope => (
                "thread-local object at block scope must be static or extern",
                "C11 §6.7.1p3: a block-scope declaration with `_Thread_local` also has `static` \
                 or `extern`",
            ),
            | Self::ThreadLocalAfterNonThreadLocal => (
                "thread-local declaration follows a non-thread-local declaration",
                "C11 §6.7.1p3: if `_Thread_local` appears in any declaration of an object, it \
                 appears in every declaration of that object",
            ),
            | Self::NonThreadLocalAfterThreadLocal => (
                "non-thread-local declaration follows a thread-local declaration",
                "C11 §6.7.1p3: if `_Thread_local` appears in any declaration of an object, it \
                 appears in every declaration of that object",
            ),
            | Self::LinkedBlockInitializer => (
                "block-scope declaration with linkage cannot have an initializer",
                "C99 §6.7.8p5: a block-scope declaration of an identifier with external or \
                 internal linkage has no initializer",
            ),
            | Self::InvalidRestrict => (
                "restrict requires a pointer to an object or incomplete type",
                "C99 §6.7.3p2: restrict qualifies only pointers to object or incomplete types",
            ),
            | Self::InvalidInline => (
                "inline requires a function other than main",
                "C99 §6.7.4p2-4: inline applies only to function identifiers other than main",
            ),
            | Self::InlineParameter => (
                "inline is not allowed on a parameter",
                "C99 §6.7.4p2: function specifiers are used only in the declaration of an \
                 identifier for a function",
            ),
            | Self::InvalidDerivedType => (
                "invalid array element or function return type",
                "C99 §6.7.5.2p1 and §6.7.5.3p1: arrays need complete object elements; functions \
                 cannot return arrays or functions",
            ),
            | Self::InvalidArrayBound => (
                "array bound requires integer type; a constant bound must be positive",
                "C99 §6.7.5.2p1: array sizes have integer type; a constant size shall be greater \
                 than zero",
            ),
            | Self::InvalidStarBound => (
                "`[*]` array bound outside a function prototype declaration",
                "C99 §6.7.5.2p4: a `[*]` size is used only in declarations with function \
                 prototype scope",
            ),
            | Self::ObjectTooLarge => (
                "object type is too large",
                "C99 §5.2.4.1: this implementation limits an object to PTRDIFF_MAX bytes so that \
                 pointer differences within it are representable (§6.5.6p9)",
            ),
            | Self::ObjectTooLargeForClang => (
                "object type is too large",
                "C99 §5.2.4.1: under Clang's rules this implementation limits an object to a \
                 size of at most 61 bits, or `size_t`'s width if narrower",
            ),
            | Self::VariableMember => (
                "fields must have a constant size",
                "C99 §6.7.5.2p2: members never have a variably modified type (§6.7.2.1p8); \
                 Clang does not support GCC's variably modified members",
            ),
            | Self::FileScopeVariableType => (
                "variably modified type is not permitted here",
                "C99 §6.7.5.2p2: only an ordinary identifier with block or prototype scope and no \
                 linkage has a variably modified type; members never do (§6.7.2.1p8)",
            ),
            | Self::IncompatibleDeclaration => (
                "redeclaration has an incompatible type",
                "C99 §6.7p4 and §6.2.7p2: declarations of the same entity require compatible types",
            ),
            | Self::IncompatibleIntrinsicDeclaration => (
                "declaration conflicts with the type of a compiler intrinsic",
                "the compiler declares this Microsoft intrinsic itself; C99 §6.2.7p2: \
                 declarations of the same function require compatible types",
            ),
            | Self::IntrinsicDefinition => (
                "a compiler intrinsic cannot be defined",
                "the compiler implements this Microsoft intrinsic, so a program declares it but \
                 does not define it",
            ),
            | Self::DuplicateDeclaration | Self::TypedefRedeclaration => (
                "identifier with no linkage is declared more than once",
                "C99 §6.7p3: a no-linkage identifier has at most one declaration in the same scope",
            ),
            | Self::ConflictingLinkage => (
                "identifier has both internal and external linkage",
                "C99 §6.2.2p4 and p7: extern inherits visible linkage; mixing internal and \
                 external linkage is undefined",
            ),
            | Self::TagKindMismatch => (
                "tag is used with a different kind",
                "C99 §6.7.2.3p2: declarations of a tag shall use the same struct, union or enum \
                 kind",
            ),
            | Self::TagRedefinition => (
                "tag is already defined",
                "C99 §6.7.2.3p1: a specific type has its contents defined at most once",
            ),
            | Self::InvalidConstant => (
                "an integer constant expression is required",
                "C99 §6.6p3 and p6: integer constant expressions restrict operators and operands",
            ),
            | Self::ConstantOverflow => (
                "constant expression overflows or has an invalid operation",
                "C99 §6.6p4: a constant expression is representable in its type; §6.5p5 forbids \
                 exceptional evaluation",
            ),
            | Self::AmbiguousEnumerator => (
                "reference to an enumeration constant is ambiguous",
                "C23 §6.7.3.3p14: the definition again declares the constant again; Clang finds \
                 both declarations while its list is open",
            ),
            | Self::InvalidEnumUnderlyingType => (
                "invalid enumeration underlying type",
                "C23 §6.7.3.3p5: the enum type specifier names an integer type that is neither an \
                 enumeration nor a bit-precise integer type",
            ),
            | Self::EnumUnderlyingMismatch => (
                "enumeration redeclared with an incompatible underlying type",
                "C23 §6.7.3.3p7: enum specifiers of one type give compatible underlying types",
            ),
            | Self::EnumFixedMismatch => (
                "enumeration declared both with and without a fixed underlying type",
                "C23 §6.7.3.3p8: an enumeration with a fixed underlying type is declared with \
                 one every time an enum type specifier is written, and defined with one",
            ),
            | Self::MisplacedEnumUnderlyingType => (
                "an enumeration's underlying type cannot be specified here",
                "C23 §6.7.3.3p6: `enum identifier : type` defines the enumeration or forms the \
                 whole declaration `enum identifier : type;`",
            ),
            | Self::EnumeratorUnderlyingRange { implicit: false } => (
                "enumerator value outside the range of the underlying type",
                "C23 §6.7.3.3p3: the value of an enumeration constant is representable in the \
                 fixed underlying type",
            ),
            | Self::EnumeratorUnderlyingRange { implicit: true } => (
                "overflow in enumeration values",
                "C23 §6.7.3.3p3: an enumerator without a value follows one that is not the \
                 underlying type's maximum",
            ),
            | Self::EnumeratorRange => (
                "enumeration values have no common supported integer type",
                "C99 §6.7.2.2p4: an enumerated type is compatible with an integer type that \
                 represents every member; this implementation requires a common type of at most \
                 64 bits",
            ),
            | Self::InvalidMember => (
                "member requires a complete object type",
                "C99 §6.7.2.1p2: members cannot have incomplete or function type except a final \
                 flexible array member",
            ),
            | Self::DuplicateMember => (
                "member name is declared more than once",
                "C99 §6.7p3 and §6.2.3p1: members have no linkage and a separate namespace per \
                 aggregate",
            ),
            | Self::InvalidBitFieldType => (
                "bit-field requires an integer type",
                "C99 §6.7.2.1p4: a bit-field has _Bool, signed int, unsigned int or another \
                 implementation-defined integer type",
            ),
            | Self::InvalidBitFieldWidth => (
                "bit-field width is negative or exceeds its type",
                "C99 §6.7.2.1p3: the width is a nonnegative integer constant expression no wider \
                 than the bit-field's type",
            ),
            | Self::NonPositiveBitIntWidth => (
                "_BitInt width is not positive",
                "C23 §6.7.3.1p4: the width N of a _BitInt is an integer constant expression of at \
                 least 1 for unsigned _BitInt",
            ),
            | Self::SignedBitIntWidth => (
                "signed _BitInt width is less than 2",
                "C23 §6.7.3.1p4: the width N of a signed _BitInt is at least 2",
            ),
            | Self::BitIntWidthTooLarge => (
                "_BitInt width exceeds BITINT_MAXWIDTH",
                "C23 §6.7.3.1p4: N is at most BITINT_MAXWIDTH: 65535 for GCC and 8388608 for Clang \
                 on x86-64, 128 on WebAssembly",
            ),
            | Self::NamedZeroWidthBitField => (
                "named bit-field has zero width",
                "C99 §6.7.2.1p3: a zero-width bit-field has no declarator",
            ),
            | Self::TypeofBitField => (
                "`typeof` applied to a bit-field",
                "C23 §6.7.3.6p3: the typeof operators shall not be applied to an expression that \
                 designates a bit-field member; GCC and Clang refuse it in every mode",
            ),
            | Self::FileScopeStatementExpression => (
                "statement expression outside a function",
                "GNU extension (GCC manual, \"Statement Exprs\"): a statement expression is \
                 allowed only inside a function body; GCC and Clang refuse it elsewhere",
            ),
            | Self::InvalidParameter => (
                "invalid function parameter declaration",
                "C99 §6.7.5.3p2 and p10: only register storage is allowed; void must be the sole \
                 unnamed parameter; §6.7.5.2p1 limits qualifiers/static to the outermost array",
            ),
        }
    }

    fn attribute_explanation(self) -> (&'static str, &'static str) {
        match self {
            | Self::PsAbi => (
                "vector convention without its feature",
                "System V AMD64 psABI §3.2.3: AVX and AVX512F give vectors of 32 and 64 bytes \
                 registers of their own",
            ),
            | Self::CallAttribute | Self::CallAttributeWarning => (
                "function attribute diagnostic",
                "GNU error/warning and Clang diagnose_if/unavailable attach a diagnostic to calls",
            ),
            | Self::Deprecated => (
                "use of a deprecated declaration",
                "C23 §6.7.13.5p6: an implementation should diagnose the use of a deprecated name",
            ),
            | Self::Unavailable => (
                "use of an unavailable declaration",
                "GNU and Clang unavailable: any use of the declaration is an error",
            ),
            | Self::DiscardedResult(_) => (
                "discarded result of a nodiscard call",
                "C23 §6.7.13.3p4: an implementation should diagnose a discarded call to a \
                 nodiscard function or type",
            ),
            | Self::IgnoredDiscard(_) => (
                "nodiscard on a function returning void",
                "a function that returns nothing has no result to discard",
            ),
            | Self::NoViableOverload => (
                "no matching function for call",
                "Clang overloadable/enable_if: a candidate needs viable argument conversions and \
                 constant true enable_if predicates",
            ),
            | Self::AmbiguousOverload => (
                "call to overloaded function is ambiguous",
                "Clang overloadable: no unique best viable candidate",
            ),
            | Self::UnknownAttribute | Self::UnknownStatementAttribute => (
                "unknown attribute ignored",
                "Clang -Wunknown-attributes: bcc does not know this attribute and ignores it",
            ),
            | Self::IgnoredAttribute => (
                "attribute ignored",
                "Clang -Wignored-attributes: the attribute does not apply to this declaration, or \
                 bcc drops its effect (see language-standards.md, \"Attribute status\")",
            ),
            | Self::IgnoredConvention => (
                "calling convention is not supported for this target",
                "Clang -Wignored-attributes: Clang warns of a calling convention it does not \
                 support for the target; bcc compiles the function with the target's own where \
                 Clang ignores it and refuses it by name where Clang still applies it \
                 (`device_kernel` on x86-64)",
            ),
            | Self::IgnoredParsingType => (
                "attribute ignored when parsing type",
                "Clang -Wignored-attributes: Clang takes the attribute for a declaration's, and a \
                 type name declares nothing, so it ignores it there and the type stays plain",
            ),
            | Self::AttributeArguments => (
                "wrong number or kind of attribute arguments",
                "GCC Attribute Syntax: cleanup takes one identifier; alias, section and \
                 visibility one string literal; constructor and destructor at most one priority; \
                 weak and used none",
            ),
            | Self::AttributeRequiresConstant => (
                "attribute requires an integer constant",
                "GCC Common Function Attributes: a constructor or destructor priority is an \
                 integer constant expression",
            ),
            | Self::InvalidPriority => (
                "constructor and destructor priorities must be integers from 0 to 65535",
                "GCC Common Function Attributes: priorities are integers from 0 to 65535 inclusive",
            ),
            | Self::ReservedPriority => (
                "constructor and destructor priorities from 0 to 100 are reserved for the \
                 implementation",
                "GCC -Wprio-ctor-dtor: priorities 0 to 100 are reserved; bundled Clang accepts \
                 them silently",
            ),
            | Self::AttributeSubject => (
                "attribute only applies to functions and global variables",
                "Clang: alias and section name a symbol, which automatic variables do not have",
            ),
            | Self::AttributeWarning(_) | Self::GccAttributeConflict => (
                "attribute ignored",
                "GCC Attribute Syntax and Clang Attributes Reference: the compiler takes the \
                 attribute's argument, or its place beside the others, as the message says",
            ),
            | Self::AttributeError => (
                "invalid attribute",
                "GCC Attribute Syntax and Clang Attributes Reference: the compiler refuses the \
                 attribute's argument, or its place beside the others, as the message says",
            ),
            | Self::TargetAttribute(_) => (
                "target attribute ignored",
                "Clang Attributes Reference, target: Clang ignores an attribute whose text names \
                 a feature or processor it does not know",
            ),
            | Self::AllocSizeAttribute(_) => (
                "alloc_size attribute ignored",
                "GCC Common Function Attributes, alloc_size: the function returns a pointer and \
                 each operand names an integer parameter, counted from one",
            ),
            | Self::InvalidAllocSizeAttribute => (
                "invalid alloc_size attribute",
                "GCC Common Function Attributes, alloc_size: one or two operands, each an integer \
                 constant naming an integer parameter, counted from one",
            ),
            | Self::UnsupportedCopy => (
                "the copy attribute is not yet supported here",
                "GCC Common Attributes, copy: bcc gives a function, a variable or a member what \
                 GCC 14's copy gives it in the cases language-standards.md lists, and refuses the \
                 others rather than give a declaration another layout, section or linkage",
            ),
            | Self::ConventionOnObject => (
                "calling convention on no function type",
                "Clang and GCC -Wignored-attributes / -Wattributes: a calling convention belongs \
                 to a function type, and the declarator declares none, so it is ignored",
            ),
            | Self::CastCallingConvention => (
                "cast between incompatible calling conventions",
                "Clang -Wcast-calling-convention: a call through the pointer uses the other \
                 convention than the function's definition, so the call may fail at run time",
            ),
            | Self::ConventionMismatch => (
                "calling convention mismatch",
                "Clang Attributes Reference, \"Calling Conventions\": a redeclaration takes the \
                 calling convention and regparm of the earlier declaration, or writes the same",
            ),
            | Self::InvalidTargetAttribute => (
                "invalid target attribute",
                "GCC x86 Function Attributes, target: the text lists features and options GCC \
                 knows, separated by commas",
            ),
            | Self::Multiversion(_) => (
                "invalid version of a multiversioned function",
                "Clang Attributes Reference, target: the versions of a function share its type, \
                 linkage and inline specification, each declaration names its version, and a call \
                 or address needs the default version",
            ),
            | Self::AmbiguousWeakAlias => (
                "reference to a name `#pragma weak` declared again is ambiguous",
                "Clang: #pragma weak NAME = TARGET declares NAME beside its earlier declaration, \
                 and a later use finds both",
            ),
            | Self::WeakUndeclared => (
                "weak identifier never declared",
                "Clang: #pragma weak applies to a declaration of the name, before or after it; \
                 none answered this one",
            ),
            | Self::WeakInternal => (
                "weak declaration cannot have internal linkage",
                "GCC Common Function Attributes: weak makes an external symbol overridable; \
                 internal and automatic identifiers have no external symbol",
            ),
            | Self::AliasDefinition => (
                "definition cannot also be an alias",
                "GCC Common Function Attributes: an alias declaration takes its definition from \
                 its target; tentative definitions are definitions",
            ),
            | Self::AliasTarget => (
                "alias must point to a defined variable or function",
                "GCC Common Function Attributes: the target names a definition in the same \
                 translation unit, by its emitted symbol name",
            ),
            | Self::IfuncTarget => (
                "ifunc must point to a defined function",
                "GCC Common Function Attributes: the resolver is a function defined in the same \
                 translation unit",
            ),
            | Self::WeakrefLinkage => (
                "weakref declaration must have internal linkage",
                "GCC Common Function Attributes: weakref requires static",
            ),
            | Self::WeakrefAlias => (
                "weakref declaration must also have an alias attribute",
                "Clang: a weakref with no target needs an alias to name one",
            ),
            | Self::WeakrefWithoutAlias => (
                "'weakref' attribute should be accompanied with an 'alias' attribute",
                "GCC Common Function Attributes: a weakref without a target takes it from an \
                 alias attribute; without one the weakref is ignored",
            ),
            | Self::WeakAfterStatic => (
                "weak declaration being applied to an already existing static definition",
                "GCC: weak is for symbols with external linkage, and an earlier static \
                 declaration gave this one internal linkage",
            ),
            | Self::IfuncResolver => (
                "ifunc resolver function must return a pointer",
                "GCC Common Function Attributes: the resolver returns the function a call reaches",
            ),
            | Self::AliasKind => (
                "alias and target must both be functions or both be variables",
                "Clang: a function cannot alias a variable, nor a variable a function",
            ),
            | Self::AliasCycle => (
                "alias definition is part of a cycle",
                "Clang: following alias targets must reach a definition",
            ),
            | Self::AliasTypeMismatch => (
                "alias and aliasee have different types",
                "Clang -Wattribute-alias: calls through the alias use the alias's type",
            ),
            | Self::SectionMismatch => (
                "section does not match previous declaration",
                "Clang -Wsection: the latest section request applies",
            ),
            | Self::BssFunction | Self::BssInitializer => (
                "BSS section cannot have non-zero bytes",
                "ELF NOBITS sections contain only zero-initialized storage",
            ),
            | Self::BssFixups => (
                "BSS section cannot have fixups",
                "ELF NOBITS sections cannot contain relocations",
            ),
            | Self::InvalidVisibility => (
                "visibility argument not supported",
                "GCC Common Function Attributes: visibility is default, hidden, internal or \
                 protected",
            ),
            | Self::CleanupNotFunction => (
                "cleanup argument is not a function",
                "GCC Common Variable Attributes: cleanup names a function to call with the \
                 variable's address",
            ),
            | Self::CleanupOverloadSet => (
                "cleanup argument is not a single function",
                "Clang Attributes Reference: cleanup requires one function, rather than an \
                 overload set",
            ),
            | Self::CleanupParameterCount => (
                "cleanup function must take one parameter",
                "Clang: the cleanup function receives only a pointer to the variable",
            ),
            | Self::CleanupParameterType => (
                "cleanup function parameter is incompatible with a pointer to the variable",
                "Clang: a pointer to the variable must convert to the parameter type; GCC calls \
                 the function as if by assignment (C99 §6.5.16.1p1)",
            ),
            | Self::JumpIntoCleanupScope => (
                "cannot jump from this goto statement to its label",
                "Clang: a jump into the scope of a cleanup variable would bypass its \
                 initialization; jumps out of it run the cleanup",
            ),
            | Self::SwitchIntoCleanupScope => (
                "cannot jump from switch statement to this case label",
                "Clang: switch dispatch into the scope of a cleanup variable would bypass its \
                 initialization",
            ),
            | Self::IndirectJumpCleanupScope => (
                "cannot jump from this indirect goto statement to one of its possible targets",
                "Clang: an indirect goto cannot enter or leave the scope of a cleanup variable",
            ),
            | Self::AttributeAfterDefinition => (
                "attribute declaration must precede definition",
                "Clang -Wignored-attributes: an attribute that a declaration adds after the \
                 definition is ignored",
            ),
            | Self::UnevaluatedStringPrefix => (
                "encoding prefix on an unevaluated string literal has no effect",
                "Clang -Winvalid-unevaluated-string: the attribute reads the string's characters",
            ),
            | Self::UnsupportedDeclspec => (
                "__declspec attribute is not supported",
                "Clang -Wignored-attributes: __declspec takes the names Clang lists for it, \
                 spelled exactly",
            ),
            | Self::DllImportOnInline => (
                "'dllimport' attribute ignored on inline function",
                "Clang -Wignored-attributes: MinGW defines inline functions in each image that \
                 uses them",
            ),
            | Self::DllImportRedeclaredInline => (
                "redeclared inline; 'dllimport' attribute ignored",
                "Clang -Wignored-attributes: MinGW defines inline functions in each image that \
                 uses them",
            ),
            | Self::DllAttributeOnRedeclaration => (
                "redeclaration should not add a DLL attribute",
                "Clang -Wdll-attribute-on-redeclaration: declare dllimport or dllexport on the \
                 first declaration",
            ),
            | Self::DllAttributeAfterUse => (
                "redeclaration cannot add a DLL attribute",
                "Clang: code before this redeclaration already reached the entity without it",
            ),
            | Self::DllImportDropped => (
                "redeclared without 'dllimport' attribute: previous 'dllimport' ignored",
                "Clang -Winconsistent-dllimport: every declaration of an imported entity must say \
                 dllimport",
            ),
            | Self::DllExportAdded => (
                "redeclared without 'dllimport' attribute: 'dllexport' attribute added",
                "Clang -Winconsistent-dllimport: on the Microsoft ABI a definition of an imported \
                 entity exports it",
            ),
            | Self::DllInternal => (
                "must have external linkage when declared dllimport or dllexport",
                "Microsoft Learn, dllexport, dllimport: only external symbols cross a DLL boundary",
            ),
            | Self::DllThreadLocal => (
                "cannot be thread local when declared dllimport or dllexport",
                "Microsoft Learn, dllexport, dllimport: each image has its own thread-local \
                 storage",
            ),
            | Self::DllImportFunctionDefinition => (
                "dllimport cannot be applied to non-inline function definition",
                "Microsoft Learn, dllexport, dllimport: an imported function is defined in \
                 another image",
            ),
            | Self::DllImportDataDefinition => (
                "definition of dllimport data",
                "Microsoft Learn, dllexport, dllimport: imported data is defined in another image",
            ),
            | Self::DllExportHidden => (
                "hidden visibility cannot be applied to 'dllexport' declaration",
                "Clang: an exported symbol is visible to other images",
            ),
            | Self::DllImportVisibility => (
                "non-default visibility cannot be applied to 'dllimport' declaration",
                "Clang: an imported symbol comes from another image",
            ),
            | _ => ("invalid attribute", "GCC Attribute Syntax"),
        }
    }

    fn statement_expression_explanation(goto: bool) -> (&'static str, &'static str) {
        if goto {
            (
                "goto jumps into a statement expression",
                "GCC Statement Exprs: jumping into a statement expression is not permitted; jumps \
                 within or out of one are permitted",
            )
        } else {
            (
                "switch dispatch jumps into a statement expression",
                "GCC Statement Exprs: an outer switch cannot dispatch to a case or default label \
                 inside a statement expression",
            )
        }
    }
}

impl SemanticErrorKind {
    /// Whether Clang reports this at a point and names no range, so that
    /// it underlines no token: an unused parameter, a variable set but not
    /// used, an unused local typedef, and a declaration that shadows another
    /// (`Sema::DiagnoseUnusedParameters`, `Sema::DiagnoseUnusedButSetDecl`,
    /// `Sema::DiagnoseUnusedNestedTypedefs`, `Sema::CheckShadow`).
    /// C99: §5.1.1.3 paragraph 1, p. 11; PDF p. 23.
    pub(crate) const fn clang_names_no_range(self) -> bool {
        match self {
            | Self::Unused(rule) => matches!(
                rule,
                UnusedRule::Parameter
                    | UnusedRule::ButSetVariable
                    | UnusedRule::ButSetParameter
                    | UnusedRule::ButSetGlobal
                    | UnusedRule::ClangLocalTypedef
            ),
            | Self::ShadowOrBody(group) =>
                !matches!(group, crate::configuration::DiagnosticGroup::EmptyBody),
            // The parser's `warn_dangling_else` and Sema's
            // `warn_consecutive_comparison` name no range; nor do the
            // `switch` warnings in `SemaStmt.cpp` but those about the
            // condition, which name it as a range of their own.
            | Self::Parentheses(group) => matches!(
                group,
                crate::configuration::DiagnosticGroup::DanglingElse
                    | crate::configuration::DiagnosticGroup::ChainedComparison
            ),
            // `JumpScopeChecker`, `ActOnSEHLeaveStmt` and
            // `CheckJumpOutOfSEHFinally` name the statement's place alone.
            // `DiagnoseSwitchLabelsFallthrough` names the label's place and
            // the statement's, and `handleFallThroughAttr` the attribute's.
            | Self::Fallthrough(_)
            | Self::FallthroughPlacement
            | Self::MustTail
            | Self::GccStatementAttributes
            | Self::SwitchCases(_)
            | Self::DeprecatedNonPrototype
            // `DoEmitAvailabilityWarning` names the use's place alone, as
            // the attribute handlers name the attribute's.
            | Self::Deprecated
            | Self::Unavailable
            | Self::IgnoredDiscard(_)
            // `checkNewAttributesAfterDef` names the attribute's place, and
            // `Sema::CheckCallingConvAttr` a convention's.
            | Self::AttributeAfterDefinition
            | Self::IgnoredConvention
            | Self::JumpIntoSehBlock
            | Self::SwitchIntoSehBlock
            | Self::IndirectJumpSehBlock
            | Self::LeaveOutsideTry
            | Self::JumpOutOfFinally => true,
            | _ => false,
        }
    }

    /// The warning group that controls this diagnostic, if any.
    pub(crate) const fn group(self) -> Option<crate::configuration::DiagnosticGroup> {
        use crate::configuration::DiagnosticGroup as G;
        match self {
            | Self::PointerConstraint(group)
            | Self::ValueWarning(group)
            | Self::Uninitialized(group)
            | Self::TypeLimits(group)
            | Self::ShadowOrBody(group)
            | Self::Parentheses(group)
            | Self::TargetAttribute(group)
            | Self::AttributeWarning(group)
            | Self::AllocSizeAttribute(group)
            | Self::Format(group, _)
            | Self::SwitchCases(group)
            | Self::ReturnFlow(group)
            | Self::Fallthrough(group)
            | Self::Prototype(group, _)
            | Self::Nonnull(group, _) => Some(group),
            | Self::UndefinedInternal(group)
            | Self::NonstringPlacement(group)
            | Self::TypePositionAttribute(group, _) => group,
            | Self::GccAttributeConflict => Some(G::GccAttributes),
            | Self::WeakUndeclared => Some(G::WeakUndeclared),
            | Self::UnterminatedString => Some(G::UnterminatedStringInitialization),
            | Self::CxxUnterminatedString => Some(G::CxxUnterminatedStringInitialization),
            | Self::Unused(rule) => Some(rule.group()),
            | Self::BoolOperation(_) => Some(G::BoolOperation),
            | Self::SignCompare => Some(G::SignCompare),
            | Self::SignCompareEquality => Some(G::SignCompareEquality),
            | Self::CastQual => Some(G::CastQual),
            | Self::IncompatibleImplicitBuiltin => Some(G::BuiltinDeclarationMismatch),
            | Self::StringPlusInt => Some(G::StringPlusInt),
            | Self::KnrPromotedParameter => Some(G::KnrPromotedParameter),
            | Self::DeprecatedNonPrototype => Some(G::DeprecatedNonPrototype),
            | Self::CallArgumentCount => Some(G::CallArgumentCount),
            | Self::MissingFieldInitializer => Some(G::MissingFieldInitializers),
            | Self::UnusedStaticFunction => Some(G::UnusedFunction),
            | Self::Main(rule) => rule.group(),
            | Self::ImplicitFunctionDeclaration => Some(G::ImplicitFunctionDeclaration),
            | Self::ImplicitLibraryFunction(_) => Some(G::ImplicitLibraryFunction),
            | Self::ImplicitInt
            | Self::ImplicitIntReturn
            | Self::ImplicitIntParameter
            | Self::ImplicitIntTypeName => Some(G::ImplicitInt),
            | Self::ReturnMismatch => Some(G::ReturnMismatch),
            | Self::VoidReturnMismatch => Some(G::VoidReturnMismatch),
            | Self::DeclarationMissingParameterType => Some(G::DeclarationMissingParameterType),
            | Self::JumpOutOfFinally => Some(G::JumpSehFinally),
            | _ => self.attribute_group(),
        }
    }

    /// The number of `cl`'s warning that [`SemanticError::msvc_message`]
    /// words this as, for one its settings name in [`CL_CODED_WARNINGS`].
    ///
    /// [`CL_CODED_WARNINGS`]: crate::configuration::CL_CODED_WARNINGS
    pub(super) const fn cl_code(self) -> Option<u16> {
        use crate::configuration::DiagnosticGroup as G;
        Some(match self {
            | Self::Unused(UnusedRule::ClParameter) => 4100,
            | Self::Unused(UnusedRule::ClVariable) => 4101,
            | Self::Unused(UnusedRule::ClInitialized) => 4189,
            | Self::SignCompare => 4018,
            | Self::SignCompareEquality => 4389,
            | Self::Parentheses(G::Parentheses) => 4706,
            | Self::ExceptionalConstant(G::ShiftCountOverflow | G::ShiftCountNegative, _) => 4293,
            | Self::JumpOutOfFinally => 4532,
            | Self::ValueWarning(G::ClConstantCondition) => 4127,
            | Self::ValueWarning(
                G::ClFloatingConversion | G::ClWideConversion | G::ClIntConversion,
            ) => 4244,
            | Self::ValueWarning(G::ClTruncation) => 4305,
            | Self::ValueWarning(G::ClNarrowingConversion) => 4242,
            | Self::ValueWarning(G::ClSignedConversion) => 4245,
            | Self::ImplicitFunctionDeclaration | Self::ImplicitLibraryFunction(_) => 4013,
            | Self::VoidReturnMismatch => 4098,
            | Self::ReturnMismatch => 4033,
            | Self::PointerConstraint(G::IntConversion) => 4047,
            | Self::PointerConstraint(G::IncompatiblePointerTypes) => 4133,
            | Self::PointerConstraint(
                G::PointerToIntCast
                | G::VoidPointerToIntCast
                | G::PointerToEnumCast
                | G::VoidPointerToEnumCast,
            ) => 4311,
            | Self::PointerConstraint(G::IntToPointerCast | G::IntToVoidPointerCast) => 4312,
            | _ => return None,
        })
    }
}

impl SemanticError {
    /// GCC 14's, Clang 23's and TCC's own words for the C type-safety
    /// diagnostics those compilers make errors or warnings by default, and
    /// for the `asm` outputs GCC and Clang cannot write, in
    /// their diagnostic formats, with the `-W` option each names (none for
    /// TCC, and none for a Clang error that no option controls); other
    /// diagnostics, and the other formats, keep bcc's.
    fn compiler_message<'d>(
        &self,
        context: &Context<'_>,
        arena: &'d Bump,
    ) -> Option<(&'d str, Option<&'static str>)> {
        use super::assembly::AsmFault;
        use crate::configuration::DiagnosticFormat as F;
        let format = context.configuration.diagnostic_format();
        let name = self.name.map_or("", |name| context.string_cache.at(name));
        let c99 = context.configuration.standard() >= crate::configuration::CStandard::C99;
        let group = self
            .kind
            .group()
            .and_then(crate::configuration::DiagnosticGroup::name);
        let iso = if c99 {
            "; ISO C99 and later do not support implicit int"
        } else {
            ""
        };
        let message = match (format, self.kind) {
            // The conversion's words, which semantic analysis put together
            // with the types (`Analyzer::conversion_wording`); GCC has one
            // group for all incompatible pointers.
            | (F::Gcc | F::Clang, SemanticErrorKind::PointerConstraint(group))
                if self.name.is_some() =>
                return Some((arena.alloc_str(name), group.option_name(format))),
            // The builtin's own words for the argument it refuses, which
            // semantic analysis put together with the type
            // (`Analyzer::overflow_arguments`); no option controls them.
            | (
                F::Gcc | F::Clang,
                SemanticErrorKind::OverflowBuiltinOperand
                | SemanticErrorKind::OverflowBuiltinResult
                | SemanticErrorKind::AtomicGenericOperand,
            ) if self.name.is_some() => return Some((arena.alloc_str(name), None)),
            // GCC names the keyword `_Alignas` however it was spelled, and
            // no option controls the warning; Clang names the keyword as
            // written.
            | (F::Gcc, SemanticErrorKind::UselessGccAlignment) =>
                return Some(("useless '_Alignas' in empty declaration", None)),
            | (F::Gcc, SemanticErrorKind::InvalidVectorElement) =>
                return Some(("invalid vector type for attribute 'vector_size'", None)),
            // GCC's `hardbool` diagnostics are in its words already; GCC
            // quotes with apostrophes where bcc's own format uses backticks.
            | (F::Gcc, SemanticErrorKind::Hardbool(_)) => {
                let text = if self.name.is_some() {
                    name
                } else {
                    self.kind.explanation().0
                };
                let mut quoted =
                    crate::util::bump::ArenaString::with_capacity_in(text.len(), arena);
                for character in text.chars() {
                    quoted.push(if character == '`' { '\'' } else { character });
                }
                return Some((quoted.into_str(), None));
            },
            | (F::Clang, SemanticErrorKind::UselessAlignment) =>
                return Some((
                    format_in!(arena, "'{name}' attribute ignored"),
                    Some("ignored-attributes"),
                )),
            // GCC words an attribute it drops by its name, under its one
            // `-Wattributes`.
            | (F::Gcc, SemanticErrorKind::IgnoredAttribute) =>
                return Some((
                    format_in!(arena, "'{name}' attribute ignored"),
                    Some("attributes"),
                )),
            // Clang 23 names the attribute as written
            // (`Sema::DiagnoseUnknownAttribute`).
            // Clang's and GCC's parsers refuse a statement expression
            // outside a function (`err_stmtexpr_file_scope` in Clang's
            // `ParseParenExpression`, `c_parser_postfix_expression` in GCC's
            // `c-parser.cc`); no option controls either.
            | (F::Clang, SemanticErrorKind::FileScopeStatementExpression) =>
                return Some(("statement expression not allowed at file scope", None)),
            | (F::Gcc, SemanticErrorKind::FileScopeStatementExpression) =>
                return Some((
                    "braced-group within expression allowed only inside a function",
                    None,
                )),
            // Clang's and GCC's words for `typeof` of a bit-field.
            | (F::Clang, SemanticErrorKind::TypeofBitField) =>
                return Some(("invalid application of 'typeof' to bit-field", None)),
            | (F::Gcc, SemanticErrorKind::TypeofBitField) =>
                return Some(("'typeof' applied to a bit-field", None)),
            | (F::Clang, SemanticErrorKind::IgnoredParsingType) =>
                return Some((
                    format_in!(arena, "'{name}' attribute ignored when parsing type"),
                    Some("ignored-attributes"),
                )),
            | (F::Clang, SemanticErrorKind::ConventionOnObject) =>
                return Some((format_in!(arena, "{name}"), Some("ignored-attributes"))),
            | (F::Gcc, SemanticErrorKind::ConventionOnObject) =>
                return Some((format_in!(arena, "{name}"), Some("attributes"))),
            | (F::Clang, SemanticErrorKind::IgnoredConvention) =>
                return Some((
                    format_in!(
                        arena,
                        "'{name}' calling convention is not supported for this target"
                    ),
                    Some("ignored-attributes"),
                )),
            | (F::Clang, SemanticErrorKind::UnknownAttribute) =>
                return Some((
                    format_in!(arena, "unknown attribute '{name}' ignored"),
                    Some("unknown-attributes"),
                )),
            // GCC 14 names a scope it does not know as such on a
            // declaration (`decl_attributes` in `attribs.cc`); Clang's
            // identity keeps bcc's words.
            | (F::Gcc, SemanticErrorKind::UnknownAttribute) => {
                let scoped = if name.contains("::")
                    && context.configuration.compiler_identity()
                        == crate::configuration::CompilerIdentity::Gcc
                {
                    "scoped "
                } else {
                    ""
                };
                let message = format_in!(arena, "'{name}' {scoped}attribute directive ignored");
                return Some((message, Some("attributes")));
            },
            // GCC ignores `cdecl`, `stdcall`, `fastcall` and `thiscall` on
            // x86-64 outside Windows, and names them so.
            | (F::Gcc, SemanticErrorKind::IgnoredConvention) => {
                let message = format_in!(arena, "'{name}' attribute ignored");
                return Some((message, Some("attributes")));
            },
            | (F::Gcc, SemanticErrorKind::UnknownStatementAttribute) => {
                let name = name.rsplit("::").next().unwrap_or(name);
                let message = format_in!(arena, "'{name}' attribute ignored");
                return Some((message, Some("attributes")));
            },
            // An error by default, which `-Wno-parentheses` controls.
            | (
                F::Clang,
                SemanticErrorKind::Parentheses(
                    crate::configuration::DiagnosticGroup::ChainedComparison,
                ),
            ) => return Some((arena.alloc_str(name), Some("parentheses"))),
            | (F::Gcc, SemanticErrorKind::IncompatibleImplicitBuiltin) => {
                let message = format_in!(
                    arena,
                    "incompatible implicit declaration of built-in function '{name}'"
                );
                return Some((message, Some("builtin-declaration-mismatch")));
            },
            // GCC's warning has no option, so `-Werror` names only itself.
            | (F::Gcc, SemanticErrorKind::UndefinedInternal(Some(_))) => {
                let message = format_in!(arena, "'{name}' used but never defined");
                let message = if self.severity() == ErrorSeverity::Error {
                    format_in!(arena, "{message} [-Werror]")
                } else {
                    message
                };
                return Some((message, None));
            },
            // No option controls it, so `-Werror` names only itself.
            | (F::Clang, SemanticErrorKind::WeakUndeclared) => {
                let message = format_in!(arena, "weak identifier '{name}' never declared");
                let message = if self.severity() == ErrorSeverity::Error {
                    format_in!(arena, "{message} [-Werror]")
                } else {
                    message
                };
                return Some((message, None));
            },
            | (F::Clang, SemanticErrorKind::AmbiguousWeakAlias) =>
                format_in!(arena, "reference to '{name}' is ambiguous"),
            | (F::Clang, SemanticErrorKind::UnterminatedString) if self.name.is_some() =>
                return Some((
                    arena.alloc_str(name),
                    Some("unterminated-string-initialization"),
                )),
            | (F::Clang, SemanticErrorKind::CxxUnterminatedString) if self.name.is_some() =>
                return Some((
                    arena.alloc_str(name),
                    Some("c++-unterminated-string-initialization"),
                )),
            | (F::Clang, SemanticErrorKind::UndefinedInternal(Some(_))) => format_in!(
                arena,
                "function '{name}' has internal linkage but is not defined"
            ),
            | (F::Clang, SemanticErrorKind::ImplicitFunctionDeclaration) if c99 => format_in!(
                arena,
                "call to undeclared function '{name}'; ISO C99 and later do not support implicit \
                 function declarations"
            ),
            | (
                F::Gcc | F::Tcc,
                SemanticErrorKind::ImplicitFunctionDeclaration
                | SemanticErrorKind::ImplicitLibraryFunction(_),
            )
            | (F::Clang, SemanticErrorKind::ImplicitFunctionDeclaration) =>
                format_in!(arena, "implicit declaration of function '{name}'"),
            | (F::Clang, SemanticErrorKind::ImplicitLibraryFunction(ty)) if c99 => format_in!(
                arena,
                "call to undeclared library function '{name}' with type '{}'; ISO C99 and later \
                 do not support implicit function declarations",
                context.string_cache.at(ty)
            ),
            | (F::Clang, SemanticErrorKind::ImplicitLibraryFunction(ty)) => format_in!(
                arena,
                "implicitly declaring library function '{name}' with type '{}'",
                context.string_cache.at(ty)
            ),
            | (F::Gcc, SemanticErrorKind::ImplicitInt) =>
                format_in!(arena, "type defaults to 'int' in declaration of '{name}'"),
            | (F::Gcc, SemanticErrorKind::ImplicitIntReturn) => "return type defaults to 'int'",
            | (F::Gcc, SemanticErrorKind::ImplicitIntTypeName) =>
                "type defaults to 'int' in type name",
            | (F::Gcc, SemanticErrorKind::ImplicitIntParameter) =>
                format_in!(arena, "type of '{name}' defaults to 'int'"),
            | (
                F::Clang,
                SemanticErrorKind::ImplicitInt
                | SemanticErrorKind::ImplicitIntReturn
                | SemanticErrorKind::ImplicitIntTypeName,
            ) => format_in!(arena, "type specifier missing, defaults to 'int'{iso}"),
            | (F::Clang, SemanticErrorKind::ImplicitIntParameter) => format_in!(
                arena,
                "parameter '{name}' was not declared, defaults to 'int'{iso}"
            ),
            | (F::Gcc, SemanticErrorKind::UnusedStaticFunction) =>
                format_in!(arena, "'{name}' declared 'static' but never defined"),
            | (F::Clang, SemanticErrorKind::UnusedStaticFunction) =>
                format_in!(arena, "unused function '{name}'"),
            | (F::Gcc, SemanticErrorKind::ReturnMismatch) =>
                "'return' with no value, in function returning non-void",
            | (F::Gcc, SemanticErrorKind::VoidReturnMismatch) =>
                "'return' with a value, in function returning void",
            | (F::Clang, SemanticErrorKind::ReturnMismatch) =>
                format_in!(arena, "non-void function '{name}' should return a value"),
            | (F::Clang, SemanticErrorKind::VoidReturnMismatch) =>
                format_in!(arena, "void function '{name}' should not return a value"),
            | (F::Tcc, SemanticErrorKind::ReturnMismatch) => "'return' with no value",
            | (F::Tcc, SemanticErrorKind::VoidReturnMismatch) => "void function returns a value",
            | (F::Gcc, SemanticErrorKind::DeclarationMissingParameterType) =>
                "parameter names (without types) in function declaration",
            | (F::Clang, SemanticErrorKind::TypeSpecifierRequired) =>
                return Some(("a type specifier is required for all declarations", None)),
            // GNU extension: GCC manual, "Extended Asm"; GCC's and Clang's
            // words for an output they cannot write.
            | (F::Gcc, SemanticErrorKind::InvalidAsm(AsmFault::ReadOnlyVariable)) =>
                format_in!(arena, "read-only variable '{name}' used as 'asm' output"),
            | (F::Clang, SemanticErrorKind::InvalidAsm(AsmFault::ReadOnlyVariable)) =>
                "invalid lvalue in asm output",
            | (F::Gcc, SemanticErrorKind::InvalidAsm(AsmFault::ImpossibleOutput)) =>
                "impossible constraint in 'asm'",
            | (F::Gcc, SemanticErrorKind::InvalidAsm(AsmFault::TiedUpdate)) =>
                "inconsistent operand constraints in an 'asm'",
            | (F::Gcc, SemanticErrorKind::RegisterUnsuitableType) => format_in!(
                arena,
                "register specified for '{name}' isn't suitable for data type"
            ),
            | (F::Gcc, SemanticErrorKind::InvalidAsm(AsmFault::RegisterVariableClobbered)) =>
                format_in!(
                    arena,
                    "'asm' specifier for variable '{name}' conflicts with 'asm' clobber list"
                ),
            | (F::Clang, SemanticErrorKind::InvalidAsm(AsmFault::RegisterVariableClobbered)) =>
                "asm-specifier for input or output variable conflicts with asm clobber list",
            | (F::Clang, SemanticErrorKind::InvalidAsm(AsmFault::TiedUpdate)) => format_in!(
                arena,
                "invalid input constraint '{}' in asm",
                name.trim_matches('"')
            ),
            | _ => return None,
        };
        Some((message, if format == F::Tcc { None } else { group }))
    }

    /// The option GCC or Clang names on a warning that `-Werror` made an
    /// error: `-Werror=X` and `-Werror,-WX`. A group that is an error by
    /// default, or GCC's pedantic warning under `-pedantic-errors`, names
    /// only itself.
    fn promoted_option<'d>(&self, context: &Context<'_>, arena: &'d Bump) -> Option<&'d str> {
        use crate::configuration::DiagnosticFormat as F;
        let group = self.kind.group()?;
        let name = if gcc_attributes(context, self.kind) {
            "attributes"
        } else {
            group.option_name(context.configuration.diagnostic_format())?
        };
        if self.severity() != ErrorSeverity::Error
            || group.default_severity() != ErrorSeverity::Warning
        {
            return None;
        }
        match context.configuration.diagnostic_format() {
            | F::Gcc if !context.configuration.pedantic_error(group) =>
                Some(format_in!(arena, "-Werror={name}")),
            | F::Clang => Some(format_in!(arena, "-Werror,-W{name}")),
            | _ => None,
        }
    }

    /// `cl`'s code and words for the diagnostics its users meet most, under
    /// the `cl` identity in its diagnostic formats; other diagnostics keep
    /// bcc's words, without a code. The pointer conversions and casts were
    /// worded by `Analyzer::msvc_conversion_wording` and
    /// `Analyzer::msvc_cast_wording`, which leave a type `cl` spells its own
    /// way unworded. Microsoft Learn: "Compiler Error C2065", "Compiler
    /// Warning (level 3) C4013", "Compiler Warning (level 1) C4033",
    /// "Compiler Warning (level 1) C4098", "Compiler Warning (level 1) C4047",
    /// "Compiler Warning (level 1 and level 3) C4133", "Compiler Warning
    /// (level 1) C4311", "Compiler Warning (level 1) C4312", "Compiler
    /// Warning (level 4) C4100", "Compiler Warning (level 3) C4101",
    /// "Compiler Warning (level 4) C4189", "Compiler Warning (level 3)
    /// C4018", "Compiler Warning (level 4) C4389", "Compiler Warning (level
    /// 4) C4706", "Compiler Warning (level 1) C4293", "Compiler Warning
    /// (level 1) C4532", "Compiler Error C2124", "Compiler Warning (level 4)
    /// C4127", "Compiler Warning (level 2) C4244", "Compiler Warning (levels
    /// 3 and 4) C4244", "Compiler Warning (level 4, off) C4242", "Compiler
    /// Warning (level 4) C4245", "Compiler Warning (level 1) C4305".
    fn msvc_message<'d>(
        &self,
        context: &Context<'_>,
        arena: &'d Bump,
    ) -> Option<(&'static str, &'d str)> {
        use crate::configuration::DiagnosticGroup as G;
        if !context.configuration.msvc_wording() {
            return None;
        }
        match self.kind {
            | SemanticErrorKind::ExceptionalConstant(
                G::ShiftCountOverflow | G::ShiftCountNegative,
                text,
            ) => return Some(("C4293", arena.alloc_str(context.string_cache.at(text)))),
            | SemanticErrorKind::ClDivideByZero => return Some(("C2124", "divide or mod by zero")),
            | SemanticErrorKind::ClReturnFlow { always, .. } => {
                let name = context.string_cache.at(self.name?);
                return Some(if always {
                    ("C4716", format_in!(arena, "'{name}': must return a value"))
                } else {
                    (
                        "C4715",
                        format_in!(arena, "'{name}': not all control paths return a value"),
                    )
                });
            },
            | _ => {},
        }
        let name = context.string_cache.at(self.name?);
        Some(match self.kind {
            | SemanticErrorKind::ClError(code) => (code.code(), arena.alloc_str(name)),
            | SemanticErrorKind::JumpOutOfFinally => (
                "C4532",
                format_in!(
                    arena,
                    "'{name}': jump out of __finally block has undefined behavior during \
                     termination handling"
                ),
            ),
            | SemanticErrorKind::Unused(UnusedRule::ClParameter) => (
                "C4100",
                format_in!(arena, "'{name}': unreferenced parameter"),
            ),
            | SemanticErrorKind::Unused(UnusedRule::ClVariable) => (
                "C4101",
                format_in!(arena, "'{name}': unreferenced local variable"),
            ),
            | SemanticErrorKind::Unused(UnusedRule::ClInitialized) => (
                "C4189",
                format_in!(
                    arena,
                    "'{name}': local variable is initialized but not referenced"
                ),
            ),
            // Worded by `Analyzer::check_sign_compare_as_cl` and
            // `Analyzer::check_condition_parentheses`.
            | SemanticErrorKind::SignCompare => ("C4018", arena.alloc_str(name)),
            | SemanticErrorKind::SignCompareEquality => ("C4389", arena.alloc_str(name)),
            | SemanticErrorKind::Parentheses(G::Parentheses) => ("C4706", arena.alloc_str(name)),
            // Worded by `Analyzer::check_conversion_as_cl` and
            // `Analyzer::check_constant_condition_as_cl`.
            | SemanticErrorKind::ValueWarning(G::ClConstantCondition) =>
                ("C4127", arena.alloc_str(name)),
            | SemanticErrorKind::ValueWarning(
                G::ClFloatingConversion | G::ClWideConversion | G::ClIntConversion,
            ) => ("C4244", arena.alloc_str(name)),
            | SemanticErrorKind::ValueWarning(G::ClTruncation) => ("C4305", arena.alloc_str(name)),
            | SemanticErrorKind::ValueWarning(G::ClNarrowingConversion) =>
                ("C4242", arena.alloc_str(name)),
            | SemanticErrorKind::ValueWarning(G::ClSignedConversion) =>
                ("C4245", arena.alloc_str(name)),
            | SemanticErrorKind::UndeclaredIdentifier
            | SemanticErrorKind::UndeclaredOutsideFunction => (
                "C2065",
                format_in!(arena, "'{name}': undeclared identifier"),
            ),
            | SemanticErrorKind::ImplicitFunctionDeclaration
            | SemanticErrorKind::ImplicitLibraryFunction(_) => (
                "C4013",
                format_in!(arena, "'{name}' undefined; assuming extern returning int"),
            ),
            | SemanticErrorKind::VoidReturnMismatch => (
                "C4098",
                format_in!(arena, "'{name}': 'void' function returning a value"),
            ),
            | SemanticErrorKind::ReturnMismatch =>
                ("C4033", format_in!(arena, "'{name}' must return a value")),
            | SemanticErrorKind::PointerConstraint(G::IntConversion) =>
                ("C4047", arena.alloc_str(name)),
            | SemanticErrorKind::PointerConstraint(G::IncompatiblePointerTypes) =>
                ("C4133", arena.alloc_str(name)),
            | SemanticErrorKind::PointerConstraint(
                G::PointerToIntCast
                | G::VoidPointerToIntCast
                | G::PointerToEnumCast
                | G::VoidPointerToEnumCast,
            ) => ("C4311", arena.alloc_str(name)),
            | SemanticErrorKind::PointerConstraint(
                G::IntToPointerCast | G::IntToVoidPointerCast,
            ) => ("C4312", arena.alloc_str(name)),
            | _ => return None,
        })
    }

    /// GCC's and Clang's words for an undeclared identifier, in their
    /// diagnostic formats.
    fn gnu_message<'d>(&self, context: &Context<'_>, arena: &'d Bump) -> Option<&'d str> {
        use crate::configuration::DiagnosticFormat as Format;
        if context.configuration.diagnostic_format() == Format::Gcc
            && self.kind == SemanticErrorKind::CpuBuiltinNotLiteral
        {
            return Some("parameter to builtin must be a string constant or literal");
        }
        let name = context.string_cache.at(self.name?);
        match (context.configuration.diagnostic_format(), self.kind) {
            | (_, SemanticErrorKind::CpuBuiltinParameter) =>
                Some(format_in!(arena, "parameter to builtin not valid: {name}")),
            | (_, SemanticErrorKind::CpuNameUnknown) => Some("invalid cpu name for builtin"),
            | (_, SemanticErrorKind::CpuFeatureUnknown) =>
                Some("invalid cpu feature string for builtin"),
            | (Format::Gcc, SemanticErrorKind::UndeclaredIdentifier) => Some(format_in!(
                arena,
                "'{name}' undeclared (first use in this function)"
            )),
            | (Format::Gcc, SemanticErrorKind::UndefinedInternal(_)) =>
                Some(format_in!(arena, "'{name}' used but never defined")),
            // Worded by `Analyzer::member_wording`.
            | (
                Format::Gcc | Format::Clang,
                SemanticErrorKind::InvalidMemberAccess
                | SemanticErrorKind::IncompleteMemberAccess
                | SemanticErrorKind::VoidValueUsed,
            ) => Some(arena.alloc_str(name)),
            | (Format::Gcc, SemanticErrorKind::TooFewArguments) =>
                Some(format_in!(arena, "too few arguments to function '{name}'")),
            | (Format::Gcc, SemanticErrorKind::TooManyArguments) =>
                Some(format_in!(arena, "too many arguments to function '{name}'")),
            | (Format::Clang, SemanticErrorKind::UndefinedInternal(_)) => Some(format_in!(
                arena,
                "function '{name}' has internal linkage but is not defined"
            )),
            | (Format::Gcc, SemanticErrorKind::UndeclaredOutsideFunction) => Some(format_in!(
                arena,
                "'{name}' undeclared here (not in a function)"
            )),
            | (
                Format::Clang,
                SemanticErrorKind::UndeclaredIdentifier
                | SemanticErrorKind::UndeclaredOutsideFunction,
            ) => Some(format_in!(arena, "use of undeclared identifier '{name}'")),
            | _ => None,
        }
    }

    /// TCC's own words for the diagnostics its users meet most, in TCC's
    /// diagnostic format (TCC mob, `tccgen.c` and `tccpp.c`; the warnings
    /// read the same in 0.9.27); other diagnostics keep bcc's.
    fn tcc_message<'d>(&self, context: &Context<'_>, arena: &'d Bump) -> Option<&'d str> {
        if context.configuration.diagnostic_format() != crate::configuration::DiagnosticFormat::Tcc
        {
            return None;
        }
        let name = self.name.map(|name| context.string_cache.at(name));
        Some(match (self.kind, name) {
            | (
                SemanticErrorKind::UndeclaredIdentifier
                | SemanticErrorKind::UndeclaredOutsideFunction,
                Some(name),
            ) => format_in!(arena, "'{name}' undeclared"),
            | (SemanticErrorKind::DuplicateDeclaration, Some(name)) =>
                format_in!(arena, "redeclaration of '{name}'"),
            | (SemanticErrorKind::TypedefRedeclaration, Some(name)) =>
                format_in!(arena, "incompatible redefinition of '{name}'"),
            | (SemanticErrorKind::IncompatibleDeclaration, Some(name)) =>
                format_in!(arena, "incompatible types for redefinition of '{name}'"),
            | (SemanticErrorKind::DuplicateDefinition, Some(name)) =>
                format_in!(arena, "redefinition of '{name}'"),
            | (SemanticErrorKind::UndefinedLabel, Some(name)) =>
                format_in!(arena, "label '{name}' used but not defined"),
            | (SemanticErrorKind::IncompleteTentativeDefinition, _) =>
                "initialization of incomplete type",
            | (SemanticErrorKind::TooFewArguments, _) => "too few arguments to function",
            | (SemanticErrorKind::TooManyArguments, _) => "too many arguments to function",
            | (SemanticErrorKind::BreakOutsideLoopOrSwitch, _) => "cannot break",
            | (SemanticErrorKind::ContinueOutsideLoop, _) => "cannot continue",
            | (SemanticErrorKind::ExpectedModifiableLvalue, _) => "lvalue expected",
            | (
                SemanticErrorKind::PointerConstraint(
                    crate::configuration::DiagnosticGroup::IncompatiblePointerTypes,
                ),
                _,
            ) => "assignment from incompatible pointer type",
            | (
                SemanticErrorKind::PointerConstraint(
                    crate::configuration::DiagnosticGroup::PointerQualifiers,
                ),
                _,
            ) => "assignment discards qualifiers from pointer target type",
            | (
                SemanticErrorKind::PointerConstraint(
                    crate::configuration::DiagnosticGroup::PointerToIntCast
                    | crate::configuration::DiagnosticGroup::IntToPointerCast,
                ),
                _,
            ) => "cast between pointer and integer of different size",
            | (
                SemanticErrorKind::PointerConstraint(
                    crate::configuration::DiagnosticGroup::ConditionalTypeMismatch,
                ),
                _,
            ) => "pointer/integer mismatch in conditional expression",
            | (
                SemanticErrorKind::PointerConstraint(
                    crate::configuration::DiagnosticGroup::PointerIntegerCompare
                    | crate::configuration::DiagnosticGroup::OrderedPointerIntegerCompare,
                ),
                _,
            ) => "pointer/integer mismatch in comparison",
            | (SemanticErrorKind::EmptyCaseRange, _) => "empty case range",
            | (SemanticErrorKind::ExcessString, _) => "initializer-string for array is too long",
            // Worded by `Analyzer::member_wording`, `void_value_wording`,
            // `pointer_mismatch_wording` and, with the conversion's
            // direction, `conversion_wording`.
            | (
                SemanticErrorKind::InvalidMemberAccess
                | SemanticErrorKind::IncompleteMemberAccess
                | SemanticErrorKind::VoidValueUsed
                | SemanticErrorKind::PointerConstraint(
                    crate::configuration::DiagnosticGroup::IntConversion
                    | crate::configuration::DiagnosticGroup::CompareDistinctPointerTypes
                    | crate::configuration::DiagnosticGroup::PointerTypeMismatch
                    | crate::configuration::DiagnosticGroup::GccConditionalPointerMismatch,
                ),
                Some(words),
            ) => arena.alloc_str(words),
            | _ => return None,
        })
    }
}

/// Whether `kind` is an attribute GCC drops, which GCC's format names under
/// its one `-Wattributes`.
fn gcc_attributes(context: &Context<'_>, kind: SemanticErrorKind) -> bool {
    context.configuration.diagnostic_format() == crate::configuration::DiagnosticFormat::Gcc
        && matches!(
            kind,
            SemanticErrorKind::IgnoredAttribute
                | SemanticErrorKind::UnknownAttribute
                | SemanticErrorKind::UnknownStatementAttribute
                | SemanticErrorKind::ConventionOnObject
                | SemanticErrorKind::IgnoredConvention
        )
}

impl ToDiagnostic for SemanticError {
    fn diagnostic_in<'d>(
        &self,
        context: &Context<'_>,
        source: SourceVectors,
        arena: &'d Bump,
    ) -> Diagnostic<'d> {
        let (message, note) = self.kind.explanation();
        // GCC names the `-Werror` that made a `-pedantic` report an error
        // (`print_option_information` in `diagnostic.cc`), which marks it
        // for the `cc1: some warnings being treated as errors` line.
        let gcc_werror = self.gcc_werror
            && context.configuration.diagnostic_format()
                == crate::configuration::DiagnosticFormat::Gcc;
        let message = if let SemanticErrorKind::ImplicitLibraryFunction(ty) = self.kind {
            format_in!(
                arena,
                "implicitly declaring library function {} with type `{}`",
                quote_spelling(self.name.map_or("", |name| context.string_cache.at(name))),
                context.string_cache.at(ty)
            )
        } else if matches!(
            self.kind,
            SemanticErrorKind::CallAttribute
                | SemanticErrorKind::CallAttributeWarning
                | SemanticErrorKind::PsAbi
                | SemanticErrorKind::Deprecated
                | SemanticErrorKind::Unavailable
                | SemanticErrorKind::DiscardedResult(_)
                | SemanticErrorKind::IgnoredDiscard(_)
                | SemanticErrorKind::ClearPaddingOperand
                | SemanticErrorKind::StaticChainOperand
                | SemanticErrorKind::NamedJump(_)
        ) {
            self.name.map_or(message, |name| {
                arena.alloc_str(context.string_cache.at(name))
            })
        } else if matches!(
            self.kind,
            SemanticErrorKind::BssFunction
                | SemanticErrorKind::BssInitializer
                | SemanticErrorKind::BssFixups
        ) {
            format_in!(
                arena,
                "BSS section '{}' cannot have {}",
                self.name.map_or("", |name| context.string_cache.at(name)),
                if self.kind == SemanticErrorKind::BssFixups {
                    "fixups"
                } else {
                    "non-zero bytes"
                }
            )
        } else if let SemanticErrorKind::C2yExtension(text) = self.kind {
            // Clang names `-Werror` before the group on every extension
            // diagnostic that is an error (`printDiagnosticOptions`).
            let option = if self.severity() == ErrorSeverity::Error {
                "-Werror,-Wc2y-extensions"
            } else {
                "-Wc2y-extensions"
            };
            format_in!(arena, "{} [{option}]", context.string_cache.at(text))
        } else if let SemanticErrorKind::PedanticConstant(text) = self.kind {
            let option = if gcc_werror {
                "-Werror=pedantic"
            } else {
                "-Wpedantic"
            };
            format_in!(arena, "{} [{option}]", context.string_cache.at(text))
        } else if let SemanticErrorKind::ConstantConversion(text)
        | SemanticErrorKind::CompilerRefusal(text)
        | SemanticErrorKind::CompilerWarning(text)
        | SemanticErrorKind::ExceptionalConstant(_, text)
        | SemanticErrorKind::FloatOverflow(text)
        | SemanticErrorKind::LiteralConversion(text) = self.kind
        {
            arena.alloc_str(context.string_cache.at(text))
        } else if let SemanticErrorKind::ImmediateOutOfRange { value, low, high } = self.kind {
            format_in!(
                arena,
                "argument value {value} is outside the valid range [{low}, {high}]"
            )
        } else if matches!(
            self.kind,
            SemanticErrorKind::SignCompare
                | SemanticErrorKind::SignCompareEquality
                | SemanticErrorKind::CastQual
                | SemanticErrorKind::Prototype(..)
                | SemanticErrorKind::StringPlusInt
                | SemanticErrorKind::MissingFieldInitializer
                | SemanticErrorKind::ValueWarning(_)
                | SemanticErrorKind::Uninitialized(_)
                | SemanticErrorKind::TypeLimits(_)
                | SemanticErrorKind::ShadowOrBody(_)
                | SemanticErrorKind::Parentheses(_)
                | SemanticErrorKind::Format(..)
                | SemanticErrorKind::FormatAttribute
                | SemanticErrorKind::FormatAttributeCount(_)
                | SemanticErrorKind::KnrPromotedParameter
                | SemanticErrorKind::DeprecatedNonPrototype
                | SemanticErrorKind::Nonnull(..)
                | SemanticErrorKind::CallArgumentCount
                | SemanticErrorKind::SwitchCases(_)
                | SemanticErrorKind::ReturnFlow(_)
                | SemanticErrorKind::Fallthrough(_)
                | SemanticErrorKind::FallthroughPlacement
                | SemanticErrorKind::MustTail
                | SemanticErrorKind::GccStatementAttributes
                | SemanticErrorKind::TargetAttribute(_)
                | SemanticErrorKind::AttributeWarning(_)
                | SemanticErrorKind::GccAttributeConflict
                | SemanticErrorKind::AttributeError
                | SemanticErrorKind::InvalidTargetAttribute
                | SemanticErrorKind::UnsupportedCopy
                | SemanticErrorKind::ConventionMismatch
                | SemanticErrorKind::CastCallingConvention
                | SemanticErrorKind::ConventionOnObject
                | SemanticErrorKind::NonstringPlacement(_)
                | SemanticErrorKind::TypePositionAttribute(..)
                | SemanticErrorKind::Multiversion(_)
                | SemanticErrorKind::AllocSizeAttribute(_)
                | SemanticErrorKind::InvalidAllocSizeAttribute
                | SemanticErrorKind::Hardbool(HardboolFault::Values | HardboolFault::Incompatible)
        ) {
            self.name.map_or(message, |name| {
                arena.alloc_str(context.string_cache.at(name))
            })
        } else if let SemanticErrorKind::Unused(rule) = self.kind {
            let (before, after) = rule.words();
            match self.name.map(|name| context.string_cache.at(name)) {
                | Some(name) if before.is_empty() => format_in!(arena, "'{name}' {after}"),
                | Some(name) if after.is_empty() => format_in!(arena, "{before} '{name}'"),
                | Some(name) => format_in!(arena, "{before} '{name}' {after}"),
                | None => before,
            }
        } else if let SemanticErrorKind::Main(MainRule::ClangSurplusParameters(count)) = self.kind {
            format_in!(
                arena,
                "too many parameters ({count}) for 'main': must be 0, 2, or 3"
            )
        } else if let SemanticErrorKind::Main(MainRule::GccAtomicParameter) = self.kind {
            self.name.map_or(message, |name| {
                let ty = context.string_cache.at(name);
                format_in!(arena, "'_Atomic'-qualified parameter type '{ty}' of 'main'")
            })
        } else if let SemanticErrorKind::PragmaPackShow(value) = self.kind {
            format_in!(arena, "value of #pragma pack(show) == {value}")
        } else if matches!(
            self.kind,
            SemanticErrorKind::ReturnMismatch | SemanticErrorKind::VoidReturnMismatch
        ) {
            // The name, the function's, is for Clang's wording.
            message
        } else if let Some(name) = self.name {
            format_in!(
                arena,
                "{message}: {}",
                quote_spelling(context.string_cache.at(name))
            )
        } else {
            message
        };
        let mut suffixed = gcc_werror;
        let message = if self.kind == SemanticErrorKind::PredefinedOutsideFunction {
            suffixed = true;
            format_in!(
                arena,
                "{message} [-Wpredefined-identifier-outside-function]"
            )
        } else {
            message
        };
        let group = self.kind.group();
        let format = context.configuration.diagnostic_format();
        let message = if let Some(group) = group.and_then(|group| group.option_name(format)) {
            suffixed = true;
            // GCC's option takes a level, and it says so.
            let level = if self.kind == SemanticErrorKind::Unused(UnusedRule::GccFileConstant)
                || (matches!(
                    self.kind.group(),
                    Some(
                        crate::configuration::DiagnosticGroup::Format
                            | crate::configuration::DiagnosticGroup::ImplicitFallthrough
                    )
                ) && context.configuration.diagnostic_format()
                    == crate::configuration::DiagnosticFormat::Gcc)
            {
                "="
            } else {
                ""
            };
            match self.promoted_option(context, arena) {
                | Some(option) => format_in!(arena, "{message} [{option}{level}]"),
                | None => format_in!(arena, "{message} [-W{group}{level}]"),
            }
        } else if let Some(
            unnamed @ (crate::configuration::DiagnosticGroup::MainSpecifier
            | crate::configuration::DiagnosticGroup::FallthroughPlacement),
        ) = group
            && self.severity() == ErrorSeverity::Error
            && context.configuration.diagnostic_format()
                == crate::configuration::DiagnosticFormat::Gcc
            && !context.configuration.pedantic_error(unnamed)
        {
            suffixed = true;
            format_in!(arena, "{message} [-Werror]")
        } else {
            message
        };
        let msvc = self.msvc_message(context, arena);
        let (message, suffixed) = match (msvc, self.compiler_message(context, arena)) {
            | (Some((_, text)), _) | (None, Some((text, None))) => (text, false),
            | (None, Some((text, Some(group)))) => {
                let option = self
                    .promoted_option(context, arena)
                    .unwrap_or_else(|| format_in!(arena, "-W{group}"));
                (format_in!(arena, "{text} [{option}]"), true)
            },
            | (None, None) => match self
                .tcc_message(context, arena)
                .or_else(|| self.gnu_message(context, arena))
            {
                | Some(words) => (words, false),
                | None => (message, suffixed),
            },
        };
        let explanation = Explanation::new(arena, message);
        let explanation = if suffixed {
            explanation.option_suffix()
        } else {
            explanation
        };
        // The note names the attribute a type position ignores.
        let note = if let SemanticErrorKind::TypePositionAttribute(_, spelling) = self.kind {
            format_in!(
                arena,
                "C23 §6.7.1p9, §6.7.7.2p1: a list after a declaration specifier or a declarator \
                 appertains to that type, and Clang applies '{}' to no type",
                context.string_cache.at(spelling)
            )
        } else {
            note
        };
        let explanation = explanation.label(self.kind.label()).note(note);
        let explanation = match msvc {
            | Some((code, _)) => explanation.msvc_code(code),
            | None => explanation,
        };
        let mut diagnostic = explanation.at(self.severity(), source);
        // `cl`'s code generator names the file by its full path and no
        // column, and `/WX` announces each of its warnings.
        if let SemanticErrorKind::ClReturnFlow { promoted, .. } = self.kind
            && msvc.is_some()
        {
            diagnostic.back_end = true;
            if promoted {
                diagnostic.treated_as_error = TreatedAsError::First;
            }
        }
        // TCC compiles a deferred `inline` function after the unit, from
        // tokens it replays, and names the line before the one it reads
        // (`error1` in `libtcc.c` subtracts the line break it is at).
        if matches!(self.kind, SemanticErrorKind::ReturnFlow(_))
            && self.order == ReportOrder::UnitEnd
            && context.configuration.diagnostic_format()
                == crate::configuration::DiagnosticFormat::Tcc
        {
            diagnostic.back_end = true;
        }
        // `cl`'s notes name places of their own.
        if let SemanticErrorKind::ClError(_) = self.kind {
            for &(site, words) in self.related.notes.iter().flatten() {
                let words = arena.alloc_str(context.string_cache.at(words));
                diagnostic = diagnostic.msvc_note(Some(site), words);
            }
        }
        if let Some(("C4706", _)) = msvc {
            diagnostic = diagnostic.msvc_note(
                None,
                "if an assignment is intended you can enclose it in parentheses, '(e1 = e2)', to \
                 silence this warning",
            );
        }
        // The reporter marks the first of these in the unit.
        if self.severity() == ErrorSeverity::Error
            && self
                .kind
                .group()
                .is_some_and(|group| context.configuration.cl_treats_as_error(group))
        {
            diagnostic.treated_as_error = TreatedAsError::First;
        }
        if let Some(previous) = self.previous {
            let label = match self.kind {
                | SemanticErrorKind::DuplicateLabel | SemanticErrorKind::DuplicateCase =>
                    "previous label is here",
                | SemanticErrorKind::NamedJump(NamedJumpFault::LoopHeader) =>
                    "loop name defined here",
                | SemanticErrorKind::NamedJump(_) => "'switch' name defined here",
                | SemanticErrorKind::JumpIntoVariableScope
                | SemanticErrorKind::SwitchIntoVariableScope
                | SemanticErrorKind::IndirectJumpIntoVariableScope =>
                    "variably modified identifier is declared here",
                | SemanticErrorKind::JumpIntoStatementExpression
                | SemanticErrorKind::SwitchIntoStatementExpression
                | SemanticErrorKind::IndirectJumpIntoStatementExpression =>
                    "statement expression begins here",
                | SemanticErrorKind::JumpIntoCleanupScope
                | SemanticErrorKind::SwitchIntoCleanupScope => "cleanup variable is declared here",
                | SemanticErrorKind::IndirectJumpCleanupScope => "possible target is here",
                | SemanticErrorKind::AliasKind | SemanticErrorKind::AliasTypeMismatch =>
                    "aliasee is declared here",
                | SemanticErrorKind::SectionMismatch => "previous attribute is here",
                | SemanticErrorKind::InitializerOverride
                | SemanticErrorKind::PartialInitializerOverride =>
                    "previous initialization is here",
                | SemanticErrorKind::FlexibleArrayBraces
                | SemanticErrorKind::FlexibleArrayDesignator =>
                    "initialized flexible array member is here",
                | SemanticErrorKind::AttributeAfterDefinition => "previous definition is here",
                // GCC's note after a conflict with an earlier declaration's
                // attributes (`diag_attr_exclusions` in `attribs.cc`).
                | SemanticErrorKind::AttributeWarning(_)
                | SemanticErrorKind::GccAttributeConflict => "previous declaration here",
                | SemanticErrorKind::Multiversion(VersionNote::Caused) =>
                    "function multiversioning caused by this declaration",
                | SemanticErrorKind::DeprecatedNonPrototype => "conflicting prototype is here",
                | SemanticErrorKind::Prototype(_, note) => note.words(),
                | SemanticErrorKind::StringPlusInt => "use array indexing to silence this warning",
                | SemanticErrorKind::Nonnull(_, note) => note.words(context, arena, Some(previous)),
                | SemanticErrorKind::ShadowOrBody(
                    crate::configuration::DiagnosticGroup::EmptyBody,
                ) => "put the semicolon on a separate line to silence this warning",
                | SemanticErrorKind::ShadowOrBody(_)
                    if context.configuration.compiler_identity()
                        == crate::configuration::CompilerIdentity::Gcc =>
                    "shadowed declaration is here",
                | SemanticErrorKind::UndefinedInternal(Some(_)) => "used here",
                | SemanticErrorKind::Fallthrough(_) => "here",
                | SemanticErrorKind::BoolOperation(_) => "did you mean to use logical not?",
                | SemanticErrorKind::Format(_, note) => note.words(context, arena),
                | SemanticErrorKind::FormatAttributeCount(count) =>
                    format_in!(arena, "expected 3, found {count}"),
                | _ => "previous declaration is here",
            };
            diagnostic = diagnostic.secondary(previous, label);
            if self.kind == SemanticErrorKind::BoolOperation(BoolOperationRule::GccBitwiseNot) {
                // GCC's note suggests inserting `!` before the `~`
                // (`build_unary_op` in `c-typeck.cc`).
                diagnostic = diagnostic.note_fix_it(FixItPlace::Before(self.reported()), "!");
            }
            if let SemanticErrorKind::Nonnull(_, note) = self.kind {
                if let Some(label) = note.second_words() {
                    diagnostic = diagnostic.secondary(previous, label);
                }
                // Clang's notes name places.
                diagnostic.related_points = true;
            }
        }
        // Clang's notes about a jump into or out of a SEH block, and at a
        // deprecated or unavailable declaration, name places.
        if matches!(
            self.kind,
            SemanticErrorKind::Deprecated
                | SemanticErrorKind::Unavailable
                | SemanticErrorKind::DiscardedResult(_)
                | SemanticErrorKind::AttributeAfterDefinition
                | SemanticErrorKind::JumpIntoSehBlock
                | SemanticErrorKind::SwitchIntoSehBlock
                | SemanticErrorKind::IndirectJumpSehBlock
        ) {
            diagnostic.related_points = true;
        }
        for (index, &(site, words)) in self
            .related
            .notes
            .iter()
            .enumerate()
            .filter_map(|(index, note)| Some((index, note.as_ref()?)))
        {
            let label = arena.alloc_str(context.string_cache.at(words));
            diagnostic = diagnostic.secondary(site, label);
            for edit in self.related.edits.iter().flatten() {
                if usize::from(edit.note) == index {
                    diagnostic = diagnostic.note_fix_it(edit.place, edit.text.text());
                }
            }
        }
        if let Some(parameter) = self.parameter {
            let label = match parameter.name {
                | Some(name) => format_in!(
                    arena,
                    "passing argument to parameter '{}' here",
                    context.string_cache.at(name)
                ),
                | None => "passing argument to parameter here",
            };
            diagnostic = diagnostic.secondary(parameter.site, label);
            // `PrintInitLocationNote` names the parameter's place.
            diagnostic.related_points = true;
        }
        for highlight in self.highlights {
            if highlight.length() != 0 {
                diagnostic = diagnostic.highlight(highlight);
            }
        }
        if self.origin.length() != 0 {
            diagnostic.reading = Some(self.origin);
        }
        if self.function_anchor.length() != 0 {
            diagnostic.function_anchor = Some(self.function_anchor);
        }
        diagnostic.point = self.kind.clang_names_no_range();
        if let Some(ConversionFixIt { value, edit }) = self.fix_it {
            diagnostic = match edit {
                | ConversionEdit::Prefix(operator) =>
                    diagnostic.fix_it(FixItPlace::Before(value), operator),
                | ConversionEdit::Parenthesize(operator) => diagnostic
                    .fix_it(FixItPlace::Before(value), format_in!(arena, "{operator}("))
                    .fix_it(FixItPlace::After(value), ")"),
                | ConversionEdit::RemoveOperator =>
                    diagnostic.fix_it(FixItPlace::Replace(Context::first_token_vector(value)), ""),
            };
        }
        if self.kind
            == SemanticErrorKind::ValueWarning(crate::configuration::DiagnosticGroup::MissingBraces)
        {
            // Clang suggests the braces around the elements, the range
            // drawn beside the caret (`InitListChecker::CheckImplicitInitList`
            // in `SemaInit.cpp`).
            let [elements, _] = self.highlights;
            diagnostic = diagnostic
                .fix_it(FixItPlace::Before(elements), "{")
                .fix_it(FixItPlace::After(elements), "}");
        }
        if matches!(
            self.kind,
            SemanticErrorKind::BoolOperation(
                BoolOperationRule::ClangBitwiseNot | BoolOperationRule::ClangBitwiseNotTrue
            )
        ) {
            // Clang suggests `!` for the `~` (`AnalyzeImplicitConversions`
            // in `SemaChecking.cpp`).
            diagnostic = diagnostic.fix_it(
                FixItPlace::Replace(Context::first_token_vector(self.reported())),
                "!",
            );
        }
        diagnostic
    }
}

impl SemanticError {
    /// The range the diagnostic was reported about, before it was moved to
    /// a place in a file: where a macro wrote it, if one did.
    fn reported(&self) -> SourceVectors {
        if self.origin.length() == 0 {
            self.source_vectors
        } else {
            self.origin
        }
    }
}

impl fmt::Display for SemanticError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind.explanation().0)
    }
}

impl std::error::Error for SemanticError {}

impl GetSeverity for SemanticError {
    fn severity(&self) -> ErrorSeverity {
        if let Some(severity) = self.extension_severity {
            return severity;
        }
        if matches!(
            self.kind,
            SemanticErrorKind::ImplicitLibraryFunction(_)
                | SemanticErrorKind::QualifiedFunction
                | SemanticErrorKind::TentativeArrayAssumedOne
                | SemanticErrorKind::GlobalRegisterCallClobbered
                | SemanticErrorKind::GlobalRegisterShared
                | SemanticErrorKind::UnusedStaticFunction
                | SemanticErrorKind::PragmaPackMalformed
                | SemanticErrorKind::PragmaPackPopEmpty
                | SemanticErrorKind::PragmaPackPopNameAlignment
                | SemanticErrorKind::PragmaPackUnterminated
                | SemanticErrorKind::PragmaPackShow(_)
                | SemanticErrorKind::PragmaPackIgnored
                | SemanticErrorKind::EmptyCaseRange
                | SemanticErrorKind::ReadOnlyLocation
                | SemanticErrorKind::PredefinedOutsideFunction
                | SemanticErrorKind::InvalidAtomicOrder
                | SemanticErrorKind::InvalidAtomicFailureOrder
                | SemanticErrorKind::UnknownAttribute
                | SemanticErrorKind::UnknownStatementAttribute
                | SemanticErrorKind::IgnoredAttribute
                | SemanticErrorKind::WeakrefWithoutAlias
                | SemanticErrorKind::CpuFeatureUnknown
                | SemanticErrorKind::IgnoredConvention
                | SemanticErrorKind::CastCallingConvention
                | SemanticErrorKind::ConventionOnObject
                | SemanticErrorKind::IgnoredParsingType
                | SemanticErrorKind::ExcessiveRegsave(_)
                | SemanticErrorKind::ReservedPriority
                | SemanticErrorKind::AliasTypeMismatch
                | SemanticErrorKind::SectionMismatch
                | SemanticErrorKind::InvalidVisibility
                | SemanticErrorKind::IgnoredTransparentUnion
                | SemanticErrorKind::UselessAlignment
                | SemanticErrorKind::UselessGccAlignment
                | SemanticErrorKind::TransparentUnionNotUnion
                | SemanticErrorKind::TransparentUnionNotDefinition
                | SemanticErrorKind::TransparentUnionPlacement(_)
                | SemanticErrorKind::InitializerOverride
                | SemanticErrorKind::PartialInitializerOverride
                | SemanticErrorKind::ConstantConversion(_)
                | SemanticErrorKind::CompilerWarning(_)
                | SemanticErrorKind::FloatOverflow(_)
                | SemanticErrorKind::ExceptionalConstant(..)
                | SemanticErrorKind::PedanticOverflow
                | SemanticErrorKind::LiteralConversion(_)
                | SemanticErrorKind::ExcessString
                | SemanticErrorKind::AttributeAfterDefinition
                | SemanticErrorKind::UnevaluatedStringPrefix
                | SemanticErrorKind::UnsupportedDeclspec
                | SemanticErrorKind::DllImportOnInline
                | SemanticErrorKind::DllImportRedeclaredInline
                | SemanticErrorKind::DllAttributeOnRedeclaration
                | SemanticErrorKind::DllImportDropped
                | SemanticErrorKind::DllExportAdded
        ) {
            ErrorSeverity::Warning
        } else {
            ErrorSeverity::Error
        }
    }
}

impl GetPosition for SemanticError {
    fn position(&self, context: &Context<'_>) -> SourcePosition {
        self.source_vectors.position(context)
    }
}

impl GetSourceVectors for SemanticError {
    fn source_vectors(&self, _context: &mut Context<'_>) -> SourceVectors {
        self.source_vectors
    }
}

/// Why a use of x86 `interrupt` or `no_caller_saved_registers` is refused.
/// The `Gcc` and `Clang` faults are one compiler's checks of a handler's
/// signature, in its words: Clang stops at the first it finds, GCC reports
/// each.
/// GNU extension: GCC manual, "x86 Function Attributes".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MachineEntryFault {
    GccFirstParameter,
    GccSecondParameter,
    GccParameterCount,
    GccResult,
    ClangResult,
    ClangParameterCount,
    ClangFirstParameter,
    ClangSecondParameter,
    /// A direct call of a handler, which only the processor enters.
    DirectCall,
    /// GCC: `interrupt` with `naked`.
    Naked,
    /// GCC: a handler or a function with `no_caller_saved_registers` would
    /// have to save SSE state, which `-mgeneral-regs-only` rules out.
    GccInterruptNeedsGeneralRegisters,
    GccExceptionNeedsGeneralRegisters,
    GccNoCallerSavedNeedsGeneralRegisters,
}

impl MachineEntryFault {
    /// The short label of the diagnostic.
    pub(super) const fn label(self) -> &'static str {
        match self {
            | Self::GccFirstParameter | Self::ClangFirstParameter => "not a pointer",
            | Self::GccSecondParameter | Self::ClangSecondParameter => "not a word-sized integer",
            | Self::GccParameterCount | Self::ClangParameterCount => "wrong number of parameters",
            | Self::GccResult | Self::ClangResult => "does not return void",
            | Self::DirectCall => "only the processor enters a handler",
            | Self::Naked => "both attributes on one function",
            | Self::GccInterruptNeedsGeneralRegisters
            | Self::GccExceptionNeedsGeneralRegisters
            | Self::GccNoCallerSavedNeedsGeneralRegisters => "compiled with SSE enabled",
        }
    }

    /// The message and note of the diagnostic.
    pub(super) const fn explanation(self) -> (&'static str, &'static str) {
        const SIGNATURE: &str = "GCC x86 Function Attributes: a handler takes a pointer to the \
                                 frame the processor pushed and, for an exception, a word-sized \
                                 error code, and returns void";
        const ENTRY: &str = "GCC x86 Function Attributes: compile the function with \
                             -mgeneral-regs-only, since GCC does not save SSE, MMX or x87 state";
        match self {
            | Self::GccFirstParameter => (
                "interrupt service routine should have a pointer as the first argument",
                SIGNATURE,
            ),
            | Self::GccSecondParameter => (
                "interrupt service routine should have 'unsigned long int' as the second argument",
                SIGNATURE,
            ),
            | Self::GccParameterCount => (
                "interrupt service routine can only have a pointer argument and an optional \
                 integer argument",
                SIGNATURE,
            ),
            | Self::GccResult => ("interrupt service routine must return 'void'", SIGNATURE),
            | Self::ClangResult => (
                "x86-64 'interrupt' attribute only applies to functions that have a 'void' return \
                 type",
                SIGNATURE,
            ),
            | Self::ClangParameterCount => (
                "x86-64 'interrupt' attribute only applies to functions that have only a pointer \
                 parameter optionally followed by an integer parameter",
                SIGNATURE,
            ),
            | Self::ClangFirstParameter => (
                "x86-64 'interrupt' attribute only applies to functions that have a pointer as \
                 the first parameter",
                SIGNATURE,
            ),
            | Self::ClangSecondParameter => (
                "x86-64 'interrupt' attribute only applies to functions that have a 'unsigned \
                 long' type as the second parameter",
                SIGNATURE,
            ),
            | Self::DirectCall => (
                "interrupt service routine cannot be called directly",
                "GCC x86 Function Attributes: only the processor enters a handler, which returns \
                 with iret",
            ),
            | Self::Naked => (
                "interrupt and naked attributes are not compatible",
                "GCC: a naked function has no epilogue, and a handler returns through its own",
            ),
            | Self::GccInterruptNeedsGeneralRegisters => (
                "sorry, unimplemented: SSE instructions aren't allowed in an interrupt service \
                 routine",
                ENTRY,
            ),
            | Self::GccExceptionNeedsGeneralRegisters => (
                "sorry, unimplemented: SSE instructions aren't allowed in an exception service \
                 routine",
                ENTRY,
            ),
            | Self::GccNoCallerSavedNeedsGeneralRegisters => (
                "sorry, unimplemented: SSE instructions aren't allowed in a function with the \
                 'no_caller_saved_registers' attribute",
                ENTRY,
            ),
        }
    }
}

/// Why a C2y named `break` or `continue` jumps nowhere.
/// C2y (N3355): §6.8.7.3p1, §6.8.7.4p1,
/// <https://www.open-std.org/jtc1/sc22/wg14/www/docs/n3355.htm>.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NamedJumpFault {
    /// No label of an enclosing statement it may jump out of or continue
    /// has the name.
    Unnamed,
    /// `continue` names a `switch`.
    SwitchContinued,
    /// The name is a loop's, but the jump is in the loop's clauses or
    /// condition rather than its body (GCC's words; Clang's are those of
    /// [`Self::Unnamed`]).
    LoopHeader,
    /// The name is a `switch`'s, and the jump is in its condition.
    SwitchHeader,
    /// Clang 23 refuses the syntax before C2y, in every dialect.
    BeforeC2y,
}

impl NamedJumpFault {
    /// The short label of the diagnostic.
    pub(super) const fn label(self) -> &'static str {
        match self {
            | Self::Unnamed => "names no enclosing loop or switch",
            | Self::SwitchContinued => "names a switch",
            | Self::LoopHeader | Self::SwitchHeader => "outside the body of the named statement",
            | Self::BeforeC2y => "named jump before C2y",
        }
    }

    /// The message and note of the diagnostic.
    pub(super) const fn explanation(self) -> (&'static str, &'static str) {
        const NOTE: &str = "C2y (N3355) §6.8.7.3p1, §6.8.7.4p1: a `continue` with an identifier \
                            appears within the iteration statement a label of that name names, \
                            and a `break` with one within such an iteration or switch statement";
        match self {
            | Self::Unnamed => ("the operand names no enclosing loop or switch", NOTE),
            | Self::SwitchContinued => ("`continue` names a switch statement", NOTE),
            | Self::LoopHeader | Self::SwitchHeader =>
                ("the operand names a statement outside of its body", NOTE),
            | Self::BeforeC2y => (
                "named `break` and `continue` are only supported in C2y",
                "Clang 23 accepts C2y (N3355) named loops only with -std=c2y or -std=gnu2y",
            ),
        }
    }
}

/// What is wrong with a GCC `hardbool` attribute, or with an operation on
/// a value of a hardbool type (`attributes/hardbool.rs`).
/// GNU extension: GCC manual, "Common Type Attributes", `hardbool`.
/// <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HardboolFault {
    /// The attribute on a type other than a plain integer type.
    Type,
    /// Two patterns that are one in the type; the diagnostic's name holds
    /// GCC's message, which names the type.
    Values,
    /// More than two arguments.
    ArgumentCount,
    /// An argument that is not an integer constant expression, on which
    /// GCC 14 crashes.
    Argument,
    /// A pattern given in another type that names a type of its own with
    /// which no conversion from the hardbool type is checked: a pointer or
    /// an aggregate assigned, initialized, passed or returned. The name
    /// holds GCC's message.
    Incompatible,
    /// An array subscript of a hardbool type, which GCC 14 takes as the
    /// stored pattern, unchecked, rather than the boolean value.
    Subscript,
    /// A hardbool parameter of an old-style function definition: a caller
    /// passes the argument promoted to `int`, whose bits GCC 14 reads as
    /// the parameter's pattern without converting it.
    OldStyleParameter,
    /// `__typeof__` of a hardbool bit-field, which GCC refuses for every
    /// bit-field ("'typeof' applied to a bit-field").
    TypeofBitField,
    /// An atomic builtin (`__atomic_*`, `__sync_*`, `__c11_atomic_*`, and so
    /// the `<stdatomic.h>` macros) on a hardbool object: GCC 14 works on the
    /// pattern there, and its results skip the check and the conversion
    /// to `_Bool` that a read makes.
    Atomic,
    /// `++`, `--` or a compound assignment of a hardbool object, which
    /// GCC 14 computes on the stored pattern rather than on the boolean
    /// value: `++` adds the true pattern to the stored one, and `|=`
    /// stores whether the stored pattern or-ed with the operand is
    /// nonzero, so the result is often no pattern of the type at all.
    Update,
}

impl HardboolFault {
    /// The short label of the diagnostic.
    pub(super) const fn label(self) -> &'static str {
        match self {
            | Self::Type => "not an integer type",
            | Self::Values => "the same pattern for `false` and `true`",
            | Self::ArgumentCount => "at most two arguments",
            | Self::Argument => "not an integer constant expression",
            | Self::Incompatible => "incompatible type",
            | Self::Update => "update of a hardbool object",
            | Self::Subscript => "hardbool subscript",
            | Self::Atomic => "atomic builtin on a hardbool object",
            | Self::TypeofBitField => "a bit-field",
            | Self::OldStyleParameter => "hardbool parameter of an old-style definition",
        }
    }

    /// The message and note of the diagnostic.
    pub(super) const fn explanation(self) -> (&'static str, &'static str) {
        const NOTE: &str = "GCC hardbool takes an integer type and at most two integer constant \
                            expressions, the patterns that stand for `false` and `true`";
        match self {
            | Self::Type => (
                "`hardbool` attribute only supported on integral types",
                NOTE,
            ),
            | Self::Values => (
                "`hardbool` attribute requires different values for `false` and `true`",
                NOTE,
            ),
            | Self::ArgumentCount => (
                "wrong number of arguments specified for `hardbool` attribute",
                NOTE,
            ),
            | Self::Argument => (
                "`hardbool` attribute argument is not an integer constant",
                "GCC hardbool takes integer constant expressions as the patterns that stand for \
                 `false` and `true`; GCC 14 fails on any other argument",
            ),
            | Self::Incompatible => (
                "incompatible types in conversion to a hardbool type",
                "GCC hardbool: a value converts to a hardbool type as to `_Bool`, except that a \
                 pointer or an aggregate converts only by a cast",
            ),
            | Self::TypeofBitField => (
                "`typeof` applied to a bit-field",
                "GCC gives a bit-field a type of its own width, which no declaration can name",
            ),
            | Self::Atomic => (
                "an atomic builtin on a hardbool object is not supported",
                "GCC hardbool: GCC 14's atomic builtins and <stdatomic.h> macros work on the \
                 stored pattern, and their results skip the check and conversion a read makes; \
                 read and assign the `_Atomic` object itself instead",
            ),
            | Self::Subscript => (
                "an array subscript of a hardbool type is not supported",
                "GCC hardbool: GCC 14 indexes with the stored pattern, unchecked, rather than the \
                 boolean value; convert the subscript, as in `a[(int)b]`",
            ),
            | Self::OldStyleParameter => (
                "a hardbool parameter of an old-style function definition is not supported",
                "GCC hardbool: a caller passes the argument promoted to `int`, whose bits GCC 14 \
                 reads as the parameter's pattern without converting it; declare the function \
                 with a prototype",
            ),
            | Self::Update => (
                "increment, decrement and compound assignment of a hardbool object are not \
                 supported",
                "GCC hardbool: GCC 14 computes these on the stored pattern rather than on the \
                 boolean value, which often stores no pattern of the type; assign the boolean \
                 result instead, as in `b = b || c`",
            ),
        }
    }
}

/// Why a `constexpr` object or compound literal breaks the C23
/// constraints on it.
/// C23 (N3220): §6.7.2 paragraphs 2-6, p. 99; PDF p. 112.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConstexprFault {
    /// A function or a declaration without an initializer.
    NotObject,
    MissingInitializer,
    /// An atomic, volatile or restrict-qualified object type.
    Qualifiers,
    /// A member with such a type, even recursively.
    MemberQualifiers,
    VariablyModified,
    /// A value that is no constant expression.
    NotConstant,
    IntegerNotIce,
    ArithmeticNotConstant,
    PointerNotNull,
    /// A conversion to the subobject's type changes the value.
    NotRepresentable,
    ComplexToReal,
    /// GCC: more than one declarator.
    MultipleDeclarators,
    /// GCC: the object's name inside its own initializer.
    SelfReference,
    /// GCC: a redeclaration of an identifier of the same scope.
    Redeclared,
}

impl ConstexprFault {
    /// The short label of the diagnostic.
    pub(super) const fn label(self) -> &'static str {
        match self {
            | Self::NotObject => "not an object definition",
            | Self::MissingInitializer => "no initializer",
            | Self::Qualifiers => "invalid qualifiers",
            | Self::MemberQualifiers => "member with invalid qualifiers",
            | Self::VariablyModified => "variably modified type",
            | Self::NotConstant => "not a constant expression",
            | Self::IntegerNotIce => "not an integer constant expression",
            | Self::ArithmeticNotConstant => "not an arithmetic constant expression",
            | Self::PointerNotNull => "not a null pointer",
            | Self::NotRepresentable => "value changes in conversion",
            | Self::ComplexToReal => "complex value",
            | Self::MultipleDeclarators => "second declarator",
            | Self::SelfReference => "used in its own initializer",
            | Self::Redeclared => "already declared in this scope",
        }
    }

    /// The message and note of the diagnostic.
    pub(super) const fn explanation(self) -> (&'static str, &'static str) {
        match self {
            | Self::NotObject => (
                "constexpr requires an initialized object declaration",
                "C23 §6.7.2p5: a constexpr declaration defines an object and has an initializer; \
                 constexpr functions are undefined behavior in C",
            ),
            | Self::MissingInitializer => (
                "a constexpr object requires an initializer",
                "C23 §6.7.2p5: the declaration shall be a definition and shall have an initializer",
            ),
            | Self::Qualifiers => (
                "a constexpr object cannot have an atomic, volatile or restrict-qualified type",
                "C23 §6.7.2p5: a constexpr object shall not have an atomic type or a type that is \
                 volatile or restrict qualified",
            ),
            | Self::MemberQualifiers => (
                "a member of a constexpr object has an atomic, volatile or restrict-qualified type",
                "C23 §6.7.2p5: no member of a constexpr object, even recursively, shall have an \
                 atomic type or a type that is volatile or restrict qualified",
            ),
            | Self::VariablyModified => (
                "a constexpr object cannot have a variably modified type",
                "C23 §6.7.2p5: a constexpr object shall not have a variably modified type",
            ),
            | Self::NotConstant => (
                "constexpr initializer is not a constant expression",
                "C23 §6.7.2p6: every value a constexpr object is initialized with is a constant \
                 expression",
            ),
            | Self::IntegerNotIce => (
                "constexpr integer initializer is not an integer constant expression",
                "C23 §6.7.2p6: an integer subobject of a constexpr object is initialized by an \
                 integer constant expression",
            ),
            | Self::ArithmeticNotConstant => (
                "constexpr initializer is not an arithmetic constant expression",
                "C23 §6.7.2p6: an arithmetic subobject of a constexpr object is initialized by an \
                 arithmetic constant expression",
            ),
            | Self::PointerNotNull => (
                "constexpr pointer initializer is not null",
                "C23 §6.7.2p6: a pointer subobject of a constexpr object is initialized by a null \
                 pointer",
            ),
            | Self::NotRepresentable => (
                "constexpr initializer is not representable in the type of the object",
                "C23 §6.7.2p5: the value of a constexpr initializer is exactly representable in \
                 its target type; no conversion may change it",
            ),
            | Self::MultipleDeclarators => (
                "constexpr may only be used with a single declarator",
                "C23 §6.7.1p12: an underspecified declaration of more than one identifier is \
                 implementation-defined; GCC rejects it",
            ),
            | Self::SelfReference => (
                "a constexpr object is used in its own initializer",
                "C23 §6.2.1p7: an underspecified identifier's scope starts when its definition is \
                 completed; GCC rejects the use",
            ),
            | Self::Redeclared => (
                "a constexpr declaration redeclares an identifier of the same scope",
                "C23 §6.7.1p12: redeclaring an identifier of the same scope this way is \
                 implementation-defined; GCC rejects it",
            ),
            | Self::ComplexToReal => (
                "constexpr initializer for a real type has a complex type",
                "C23 §6.7.2p6: an object of real floating type is initialized by a value of \
                 integer or real floating type",
            ),
        }
    }
}

/// What a decimal floating operand was combined with.
/// C23: §6.3.1.8 paragraph 1, pp. 48-49; PDF pp. 61-62.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MixedDecimal {
    /// A standard (binary) floating type.
    Floating,
    Complex,
    /// A GNU vector type, which GCC refuses the same way.
    Vector,
}

/// The note of a refused declaration of a multiversioned function: the
/// earlier declaration it conflicts with, or the one that made the function
/// multiversioned.
/// Clang extension: Clang Attributes Reference, "target".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum VersionNote {
    Previous,
    Caused,
}
