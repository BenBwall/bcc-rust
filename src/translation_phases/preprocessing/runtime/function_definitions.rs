//! Finds where file-scope function definitions end in the output tokens of
//! a translation unit being compiled under GCC's identity. GCC compiles each
//! function with the options a `#pragma GCC optimize` put in force, and puts
//! the command line's options back in force when the definition ends
//! (`invoke_set_current_function_hook` in `function.cc`, from
//! `finish_function`), without redefining the macros the pragma did: a
//! later `#pragma GCC optimize`, `pop_options` or `reset_options` then
//! compares its options with the command line's, and redefines only what
//! differs from those (`c_cpp_builtins_optimize_pragma` in
//! `c-family/c-cppbuiltin.cc`). bcc preprocesses the whole unit before
//! parsing, so the preprocessor follows the file-scope braces itself: a
//! `{` at file scope opens a function body only after a declarator's
//! parentheses or brackets closed since the last body or record ended, and
//! not after an `=` that begins an initializer, nor after a `struct`,
//! `union` or `enum` keyword with at most a tag, attributes and a C23
//! enumeration's `: type` after it, which open a member or enumerator
//! list. A `{` it cannot tell is taken for no body, the direction whose
//! error cannot leave a macro a region defined in force where GCC
//! undefines it: a body taken for no body leaves the pragma's options in
//! force, which a later `pop_options` or `reset_options` compares with, as
//! GCC would have compared the command line's. The watch
//! runs only while a pragma's options are in force (`reader.rs`), and
//! under `-E`, where GCC runs no parser, not at all.
//! GNU extension: GCC manual, "Function Specific Option Pragmas".
//! C99: §6.9.1 paragraph 1, p. 141; PDF p. 153 (function definitions).

/// One output token, as the watch reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Lexeme {
    /// `(` or `[`.
    Open,
    /// `)` or `]`.
    Close,
    OpenBrace,
    CloseBrace,
    Semicolon,
    /// `=`.
    Assign,
    /// `:`, which begins a C23 enumeration's underlying type.
    Colon,
    /// `struct`, `union` or `enum`.
    Tag,
    Identifier,
    /// `__attribute__`, `__declspec`, `_Alignas` and the like, which may
    /// stand between a tag keyword and its name.
    Attribute,
    Other,
}

/// How far a record or enumeration specifier has been read at file scope.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Tag {
    #[default]
    None,
    /// The keyword, and perhaps attributes.
    Keyword,
    /// The tag after it.
    Named,
    /// An enumeration's `:` and its underlying type.
    Base,
}

/// What stood at file scope since the last body ended, which decides
/// whether a brace opens one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Before {
    #[default]
    Nothing,
    /// A declarator's parentheses or brackets closed.
    Declarator,
    /// An `=` began an initializer, until the declaration's `;`.
    Initializer,
}

/// Where the output tokens stand among file-scope declarations.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(in crate::translation_phases::preprocessing) struct DefinitionWatch {
    /// Whether the watch runs: a pragma's options are in force.
    pub(super) active: bool,
    /// Open parentheses and brackets.
    parentheses:       u32,
    /// Open braces.
    braces:            u32,
    /// Whether the outermost open brace began a function body.
    body:              bool,
    /// Whether the last file-scope token was an attribute keyword, whose
    /// parentheses follow.
    after_attribute:   bool,
    /// What stood at file scope before the next brace.
    before:            Before,
    tag:               Tag,
}

impl DefinitionWatch {
    /// Starts the watch at file scope.
    pub(in crate::translation_phases::preprocessing) const fn start() -> Self {
        Self {
            active:          true,
            parentheses:     0,
            braces:          0,
            body:            false,
            after_attribute: false,
            before:          Before::Nothing,
            tag:             Tag::None,
        }
    }

    /// Reads `lexeme`; returns whether it ends a function definition.
    pub(super) fn next(&mut self, lexeme: Lexeme) -> bool {
        let file_scope = self.parentheses == 0 && self.braces == 0;
        if file_scope {
            self.after_attribute = lexeme == Lexeme::Attribute;
        }
        match lexeme {
            // A `(` right after a tag, not after an attribute keyword, can
            // only begin a declarator: `struct S (f)(void) {`.
            | Lexeme::Open => {
                if file_scope && self.tag == Tag::Named && !self.after_attribute {
                    self.tag = Tag::None;
                }
                self.parentheses += 1;
            },
            | Lexeme::Close => {
                self.parentheses = self.parentheses.saturating_sub(1);
                if self.parentheses == 0
                    && self.braces == 0
                    && self.tag == Tag::None
                    && self.before == Before::Nothing
                {
                    self.before = Before::Declarator;
                }
            },
            | Lexeme::OpenBrace => {
                if file_scope {
                    self.body = self.before == Before::Declarator && self.tag == Tag::None;
                    self.tag = Tag::None;
                }
                self.braces += 1;
            },
            | Lexeme::CloseBrace => {
                self.braces = self.braces.saturating_sub(1);
                if self.braces == 0 && self.parentheses == 0 {
                    let ended = self.body;
                    self.body = false;
                    if ended {
                        self.before = Before::Nothing;
                    }
                    return ended;
                }
            },
            | _ if !file_scope => {},
            // An old-style definition's parameter declarations end in `;`
            // between its declarator and its body.
            | Lexeme::Semicolon => {
                if self.before == Before::Initializer {
                    self.before = Before::Nothing;
                }
                self.tag = Tag::None;
            },
            | Lexeme::Assign => self.before = Before::Initializer,
            | Lexeme::Tag => self.tag = Tag::Keyword,
            | Lexeme::Colon if self.tag != Tag::None => self.tag = Tag::Base,
            | Lexeme::Identifier =>
                self.tag = match self.tag {
                    | Tag::Keyword => Tag::Named,
                    | Tag::Base => Tag::Base,
                    | _ => Tag::None,
                },
            | Lexeme::Attribute => {},
            | Lexeme::Colon | Lexeme::Other if self.tag == Tag::Base => {},
            | Lexeme::Colon | Lexeme::Other => self.tag = Tag::None,
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DefinitionWatch,
        Lexeme as L,
    };

    /// The positions of the lexemes that end a definition, a bit each.
    fn ends(lexemes: &[L]) -> u64 {
        let mut watch = DefinitionWatch::start();
        (0..lexemes.len())
            .filter(|&index| watch.next(lexemes[index]))
            .fold(0, |ends, index| ends | 1 << index)
    }

    #[test]
    fn a_function_body_ends_a_definition() {
        // int f(void) { return 0; }
        let lexemes = [
            L::Other,
            L::Identifier,
            L::Open,
            L::Other,
            L::Close,
            L::OpenBrace,
            L::Other,
            L::Other,
            L::Semicolon,
            L::CloseBrace,
        ];
        assert_eq!(ends(&lexemes), 1 << 9);
    }

    #[test]
    fn records_enumerations_and_initializers_are_no_bodies() {
        // struct S { int a; }; enum { A }; int x[] = { 1 };
        // struct __attribute__((packed)) T { int b; } y;
        let lexemes = [
            L::Tag,
            L::Identifier,
            L::OpenBrace,
            L::Other,
            L::Identifier,
            L::Semicolon,
            L::CloseBrace,
            L::Semicolon,
            L::Tag,
            L::OpenBrace,
            L::Identifier,
            L::CloseBrace,
            L::Semicolon,
            L::Other,
            L::Identifier,
            L::Open,
            L::Close,
            L::Assign,
            L::OpenBrace,
            L::Other,
            L::CloseBrace,
            L::Semicolon,
            L::Tag,
            L::Attribute,
            L::Open,
            L::Open,
            L::Identifier,
            L::Close,
            L::Close,
            L::Identifier,
            L::OpenBrace,
            L::Other,
            L::Identifier,
            L::Semicolon,
            L::CloseBrace,
            L::Identifier,
            L::Semicolon,
        ];
        assert_eq!(ends(&lexemes), 0);
    }

    #[test]
    fn an_enumeration_with_an_underlying_type_is_no_body() {
        // enum E : unsigned int { A }; enum : T { B } e; int x[2] = { 1 };
        let lexemes = [
            L::Tag,
            L::Identifier,
            L::Colon,
            L::Other,
            L::Other,
            L::OpenBrace,
            L::Identifier,
            L::CloseBrace,
            L::Semicolon,
            L::Tag,
            L::Colon,
            L::Identifier,
            L::OpenBrace,
            L::Identifier,
            L::CloseBrace,
            L::Identifier,
            L::Semicolon,
            L::Other,
            L::Identifier,
            L::Open,
            L::Other,
            L::Close,
            L::Assign,
            L::OpenBrace,
            L::Other,
            L::CloseBrace,
            L::Semicolon,
        ];
        assert_eq!(ends(&lexemes), 0);
    }

    #[test]
    fn a_parenthesized_name_after_a_tag_is_a_declarator() {
        // struct S (f)(void) { } struct __attribute__((p)) T { };
        let lexemes = [
            L::Tag,
            L::Identifier,
            L::Open,
            L::Identifier,
            L::Close,
            L::Open,
            L::Other,
            L::Close,
            L::OpenBrace,
            L::CloseBrace,
            L::Tag,
            L::Attribute,
            L::Open,
            L::Open,
            L::Identifier,
            L::Close,
            L::Close,
            L::Identifier,
            L::OpenBrace,
            L::CloseBrace,
            L::Semicolon,
        ];
        assert_eq!(ends(&lexemes), 1 << 9);
    }

    #[test]
    fn a_function_returning_a_record_and_an_old_style_one_are_bodies() {
        // struct S *f(void) { } int g(a) int a; { }
        let lexemes = [
            L::Tag,
            L::Identifier,
            L::Other,
            L::Identifier,
            L::Open,
            L::Other,
            L::Close,
            L::OpenBrace,
            L::CloseBrace,
            L::Other,
            L::Identifier,
            L::Open,
            L::Identifier,
            L::Close,
            L::Other,
            L::Identifier,
            L::Semicolon,
            L::OpenBrace,
            L::CloseBrace,
        ];
        assert_eq!(ends(&lexemes), 1 << 8 | 1 << 18);
    }
}
