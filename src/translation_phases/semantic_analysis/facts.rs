//! Retained semantic facts. `control`/`builder`/`ancestry` own control and
//! lifetime production and queries. `correspondence` retains declaration
//! occurrences and parameter metadata; `parameters` records incoming/body
//! aliases; `sizes`/`bounds` finalize shared size DAGs and typed bound sites.
//! `resolved` produces normalized designations, point-of-use calls, owning
//! member identities and statement-expression tails alongside ordinary
//! traversal; `builtin_instances` retains checked builtin operands, and
//! `effects` summarizes each expression's effect classes and retains its
//! effects-only evaluation recipes. `symbols` retains entity attributes,
//! aliases, constructor and destructor registrations and attribute
//! capability refusals. `entities` completes linked entities, symbol requests
//! and function policy after attribute and definition finalization.
//! `initializer_plans` retains the subobject placement the current-object
//! checker accepted for each initializer. `assembly` retains each checked
//! GNU `asm` statement's template, operand locations and clobbers. Regions
//! distinguish lexical scope, VM declaration protection, GNU cleanup
//! declarations and GNU block expressions; transitions are compact parent-chain
//! runs, never ancestor lists. C99: §6.2.1, pp. 29-30; PDF pp. 41-42; §6.2.4p6,
//! p. 32; PDF p. 44; §6.8.4-6.8.6, pp. 133-139; PDF pp. 145-151.

pub(super) mod ancestry;
mod assembly;
mod bounds;
pub(super) mod builder;
mod builtin_instances;
mod control;
pub(super) mod correspondence;
pub(super) mod effects;
pub(super) mod entities;
mod function_extensions;
pub(super) mod global_registers;
mod initializer_plans;
mod parameters;
mod reachability;
pub(super) mod resolved;
mod sizes;
mod symbols;

pub(crate) use assembly::*;
pub(crate) use builtin_instances::{
    BuiltinCallFacts,
    BuiltinOperand,
};
pub(crate) use control::*;
pub(crate) use correspondence::{
    CorrespondenceFacts,
    EntityId,
    OccurrenceId,
    ParameterFacts,
};
pub(crate) use effects::{
    EffectContext,
    EffectFacts,
    EffectRecipe,
};
pub(crate) use entities::{
    BodyEmission,
    EntityFacts,
    FunctionEnd,
    RegisterVariable,
    SymbolRequest,
};
#[cfg_attr(
    not(test),
    expect(
        unused_imports,
        reason = "Retained record types are exposed for inspection."
    )
)]
pub(crate) use entities::{
    Entity,
    FunctionPolicy,
};
pub(crate) use function_extensions::*;
pub(crate) use initializer_plans::*;
pub(crate) use resolved::{
    ArgumentFacts,
    CallFacts,
    Callee,
    Designation,
    ResolvedFacts,
};
pub(crate) use sizes::*;
pub(crate) use symbols::*;
