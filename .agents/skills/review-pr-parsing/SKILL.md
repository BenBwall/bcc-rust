---
name: review-pr-parsing
description: Review bcc-rust C language parser changes for C99 grammar, AST shape, typedef ambiguity, scope, recursive descent control and nesting-depth accounting, synchronization, diagnostics, and provenance. Use for changes to the parsing module or shared types and phase interfaces that affect syntax parsing.
---

# Review PR Parsing

Read [the shared review contract](../review-pr/references/review-contract.md) completely. Read `.agents/AGENTS.md`, `GLOSSARY.md`, `parser-roadmap.md`, the applicable phase plan or compliance checklist, `src/translation_phases.rs`, and `src/translation_phases/parsing.rs` with the `parsing/` submodules the change touches. Treat the roadmap as authoritative for current phase boundaries. Verify disputed language rules against WG14 N1256 §6.1-§6.9.

Review syntax parsing as recursive descent: each production is a `parse_*` method on `Parser` in `parsing/grammar/` that calls the productions it is built from, and the expression production holds the Double-E precedence reducer. Check:

- complete C99 production alternatives and binding shape for each changed grammar family;
- declarator precedence and the identifier-binding path through pointers, arrays, functions, parentheses, and abstract forms;
- expression precedence, associativity, lvalue-independent syntax facts, cast/grouping ambiguity, postfix chains, conditional expressions, and comma boundaries when affected;
- declaration-versus-expression and cast-versus-grouping decisions using parser-visible typedef and ordinary-name classification;
- scope entry, publication, shadowing, restoration, and distinct C namespaces needed to choose grammar;
- ownership of lookahead and delimiters between a production and the productions it calls, typed results (`None` only propagates a recorded terminal resource failure), the reducer's operator and operand stacks, and EOF;
- production entry: every production passes `Parser::enter_production`, paired with `leave_production` on each successful entry, so nesting counts against `--max-nesting-depth`; flag stack-growth checks, explicit continuation stacks, and bulky recovery code left in a production's native frame instead of an `#[inline(never)]` helper;
- immutable AST nodes referenced in the translation-unit arena, ordered children, explicit recovered variants, and complete original-source provenance; and
- diagnostics and synchronization that preserve the nearest caller-owned boundary and following valid construct.

Keep syntax and semantics separate. Flag a semantic check in the parser when it prematurely constrains valid syntax or corrupts the AST, but do not demand type checking, constraint validation, linkage analysis, or code generation, which belong to semantic analysis and the middle end.

For every changed production or `Parser` state field, enumerate its entry, each call to a child production, reducer pushes and reductions, recovery through `Parser::recover`, and every return path, early ones included. For ambiguous tokens such as identifiers, colons, braces, parentheses, and commas, test both grammar owners and nested contexts. A locally correct parse is insufficient if scope, nesting-depth, scratch-pool, or provenance state is wrong for the next declaration or statement.

The `review-pr-error-recovery` pass owns the exhaustive cross-phase recovery matrix; this skill owns the parser-domain contract that defines valid syntax, caller ownership, and recovered AST shape. Report overlapping root causes normally so the Review Lead can deduplicate them.

Complete only after every changed production, ambiguity decision, production entry and exit, scope effect, synchronization boundary, AST result, and roadmap claim is accounted for.
