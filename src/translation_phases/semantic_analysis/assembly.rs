//! Checks GNU assembly statements inside functions and retains what
//! lowering needs to emit them. Each operand expression is analyzed by the
//! ordinary expression work; once all are typed, [`Analyzer::finish_assembly`]
//! parses each constraint, picks the operand's location (a register, the
//! lvalue's memory, an immediate, a tied output or a flag), records the value
//! conversion of every operand read from a register, and parses the clobbers
//! and the template against the operands and goto labels. A statement with
//! any error retains no facts.
//!
//! For `asm ("addl %1, %0" : "+r" (x) : "g" (5));` operand 0 is `x` read
//! and written in a general register, operand 1 is the immediate 5, and
//! the template is the text `addl `, operand 1, `, ` and operand 0.
//!
//! Read [`Analyzer::assembly_statement`] and [`Analyzer::finish_assembly`],
//! then `constraints.rs`, `template.rs` and `registers.rs`.
//!
//! C99: §J.5.10, p. 514; PDF p. 526 (`asm` as a common extension); an
//! output is a modifiable lvalue as an assignment's left operand is,
//! §6.5.16p2, p. 91; PDF p. 103; `n` operands are integer constant
//! expressions, §6.6p6, p. 95; PDF p. 107; goto labels follow §6.8.6.1p1,
//! p. 137; PDF p. 149.
//! GNU extension: GCC manual, "Extended Asm" and "Constraints for asm
//! Operands". <https://gcc.gnu.org/onlinedocs/gcc/Extended-Asm.html>

// Grammars of the statement's strings
mod constraints;
mod registers;
mod template;

use constraints::{
    Constraint,
    ConstraintFault,
    Tie,
};
pub(super) use registers::{
    RegisterName,
    register_variable,
};
use template::{
    Names,
    TemplateFault,
};

use super::{
    Analyzer,
    AsmClobbers,
    AsmFacts,
    AsmOperandFacts,
    AsmOperandKind,
    AsmPiece,
    AsmRegisterClass,
    AsmRole,
    ConstantClass,
    ConversionKind,
    ExpressionInfo,
    JumpId,
    Scalar,
    SemanticErrorKind,
    TagKind,
    TypeId,
    TypeKind,
    ValueCategory,
    Work,
    reachability::Nested,
    statements::StatementWork,
};
use crate::{
    configuration::RuleSet,
    ir::{
        X87Fault,
        X87Place,
        X87Plan,
        X87Use,
    },
    translation_phases::{
        SourceVectors,
        parsing::{
            Asm,
            declaration_syntax::TypeQualifiers,
            syntax::{
                Expression,
                Statement,
            },
        },
        preprocessing::{
            StringTokenType,
            Token,
            TokenType,
        },
    },
    util::{
        bump::ArenaVec,
        string_cache::StringCacheId,
    },
};

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Schedules the operand expressions of a statement-level `asm`, with
    /// [`StatementWork::AssemblyDone`] after them, and records each goto
    /// label as a jump of the statement, checked as a `goto` is.
    /// GNU extension: GCC manual, "Extended Asm", "Goto Labels".
    pub(super) fn assembly_statement(
        &mut self,
        statement: &'tu Statement<'tu>,
        asm: &'tu Asm<'tu>,
    ) {
        if asm.recovered {
            return;
        }
        let mut jumps = ArenaVec::new_in(self.scratch);
        if asm.qualifiers.goto {
            for &label in asm.labels {
                jumps.extend(self.label(statement, label, false));
            }
        }
        let jumps = &*self.context.tu_arena().alloc_slice_copy(&jumps);
        self.work
            .push(Work::StatementWork(StatementWork::AssemblyDone(
                statement, asm, jumps,
            )));
        // Clang finishes no full expression for an operand, so it does not
        // check its conversions (`Nested::AsmOperands`).
        if self.context.configuration.compiler_identity().rules() == RuleSet::Clang {
            let completion = self.begin_completed_checks(Nested::AsmOperands);
            self.work.push(Work::DropCompletedChecks(completion));
        }
        for operand in asm.operands.iter().rev() {
            self.work.push(Work::Expression(operand.expression));
        }
    }

    /// Checks a statement-level `asm` whose operands are typed and retains
    /// its facts when it has no error.
    pub(super) fn finish_assembly(
        &mut self,
        statement: &'tu Statement<'tu>,
        asm: &'tu Asm<'tu>,
        jumps: &'tu [JumpId],
    ) {
        let errors = self.semantic_errors;
        let facts = self.check_assembly(asm, jumps);
        // A goto label without a jump is in tainted code, which has errors.
        if let Some(facts) = facts
            && self.semantic_errors == errors
            && jumps.len() == asm.labels.len()
        {
            _ = self
                .assembly
                .insert(std::ptr::from_ref(statement).addr(), facts);
        }
    }

    fn check_assembly(
        &mut self,
        asm: &'tu Asm<'tu>,
        jumps: &'tu [JumpId],
    ) -> Option<AsmFacts<'tu>> {
        let tu = self.context.tu_arena();
        let text = self.assembly_string(asm.template?)?;
        let basic = asm.sections == 0;
        if asm.operands.len() > MAX_OPERANDS {
            self.assembly_error(AsmFault::TooManyOperands, asm.source_vectors, None);
            return None;
        }
        let mut names = ArenaVec::new_in(self.scratch);
        for (index, operand) in asm.operands.iter().enumerate() {
            let name = operand.name.map(|name| {
                &*self
                    .scratch
                    .alloc_str(self.context.string_cache.at(name.name))
            });
            if let Some(name) = operand.name
                && asm.operands[..index]
                    .iter()
                    .any(|other| other.name.is_some_and(|other| other.name == name.name))
            {
                self.assembly_error(
                    AsmFault::DuplicateName,
                    name.source_vectors,
                    Some(name.name),
                );
                return None;
            }
            names.push(name);
        }
        let outputs = asm
            .operands
            .iter()
            .take_while(|operand| operand.output)
            .count();
        let constraints = self.assembly_constraints(asm)?;
        let x87_clobbers = self.x87_clobbers(asm);
        let operands = self.assembly_operands(asm, &names, outputs, &constraints, x87_clobbers)?;
        let mut valid = true;
        let mut clobbers = AsmClobbers::default();
        let rules = self.context.configuration.compiler_identity().rules();
        for &token in asm.clobbers {
            let name = self.assembly_string(token)?;
            // WebAssembly names no registers: Clang takes only the generic
            // `memory` and `cc` there.
            let known = if self.wasm_assembly() {
                matches!(name, "memory" | "cc") && registers::clobber(name, rules, &mut clobbers)
            } else {
                registers::clobber(name, rules, &mut clobbers)
            };
            if !known {
                self.assembly_error(
                    AsmFault::UnknownRegister,
                    token.source_vectors,
                    Some(token.contents),
                );
                valid = false;
            }
        }
        if valid {
            valid = self.check_clobber_conflicts(asm, operands, clobbers)
                && self.check_x87_stack(asm, operands, clobbers);
        }
        let template = if basic {
            &*tu.alloc_slice_copy(&[AsmPiece::Text(text)])
        } else {
            let mut labels = ArenaVec::new_in(self.scratch);
            for label in asm.labels {
                labels.push(
                    &*self
                        .scratch
                        .alloc_str(self.context.string_cache.at(label.name)),
                );
            }
            // GCC numbers the input each `+` output reads after the written
            // inputs, and the goto labels after those.
            let mut updates = ArenaVec::new_in(self.scratch);
            for (index, operand) in operands.iter().enumerate() {
                if operand.role == AsmRole::Update {
                    updates.push(u32::try_from(index).ok()?);
                }
            }
            let names = Names {
                operands: &names,
                updates:  &updates,
                labels:   &labels,
            };
            let intel = self.context.configuration.code_options().intel_syntax;
            match template::parse(text, &names, intel, tu) {
                | Ok(pieces) => self.size_suffixes(asm, operands, pieces)?,
                | Err(fault) => {
                    let token = asm.template?;
                    let fault = match fault {
                        | TemplateFault::Escape => AsmFault::Escape,
                        | TemplateFault::OperandNumber => AsmFault::OperandNumber,
                        | TemplateFault::Name => AsmFault::OperandName,
                        | TemplateFault::Modifier => AsmFault::Modifier,
                        | TemplateFault::Dialect => AsmFault::Dialect,
                    };
                    self.assembly_error(fault, token.source_vectors, None);
                    return None;
                },
            }
        };
        let goto = asm.qualifiers.goto;
        valid.then_some(AsmFacts {
            volatile: asm.qualifiers.volatile || basic || goto || outputs == 0,
            template,
            operands,
            clobbers,
            jumps,
        })
    }

    /// The template with each `%z` replaced by the AT&T suffix of its
    /// operand's own mode, as GCC prints it: the C type of the operand, not
    /// the register that holds it (an `int` in an SSE register is `l`, a
    /// `float` in a general register `s`), `s`, `l` or `t` for floating
    /// types, and the byte size of an aggregate memory or register operand.
    /// `%z` on a numeric immediate, a flag output or any other operand is an
    /// error. No `z` is left for lowering or a back end.
    /// GNU extension: GCC manual, "x86 Operand Modifiers", `z`.
    fn size_suffixes(
        &mut self,
        asm: &'tu Asm<'tu>,
        operands: &[AsmOperandFacts<'tu>],
        pieces: &'tu [AsmPiece<'tu>],
    ) -> Option<&'tu [AsmPiece<'tu>]> {
        if !pieces.iter().any(|piece| {
            matches!(
                piece,
                AsmPiece::Operand {
                    modifier: Some(b'z'),
                    ..
                }
            )
        }) {
            return Some(pieces);
        }
        let mut resolved = ArenaVec::with_capacity_in(pieces.len(), self.context.tu_arena());
        for &piece in pieces {
            let AsmPiece::Operand {
                operand,
                modifier: Some(b'z'),
            } = piece
            else {
                resolved.push(piece);
                continue;
            };
            // Intel syntax names no size in the mnemonic, of any operand.
            if self.context.configuration.code_options().intel_syntax {
                continue;
            }
            let Some(suffix) = self.size_suffix(&operands[operand as usize]) else {
                let source = asm
                    .template
                    .map_or(asm.source_vectors, |token| token.source_vectors);
                self.assembly_error(AsmFault::SizeModifier, source, None);
                return None;
            };
            resolved.push(AsmPiece::Text(suffix));
        }
        Some(resolved.leak())
    }

    /// The suffix `%z` writes for an operand, or `None` where GCC reports
    /// "invalid operand type used with operand code 'z'".
    fn size_suffix(&mut self, operand: &AsmOperandFacts<'tu>) -> Option<&'static str> {
        let info = self.expression_info(operand.expression);
        let ty = match (operand.role, operand.kind) {
            | (_, AsmOperandKind::Flag(_))
            | (AsmRole::Input, AsmOperandKind::Immediate { symbolic: false }) => return None,
            // A symbol's address is a 64-bit constant.
            | (AsmRole::Input, AsmOperandKind::Immediate { symbolic: true }) => return Some("q"),
            | (AsmRole::Input, AsmOperandKind::Memory) | (AsmRole::Output | AsmRole::Update, _) =>
                self.value_type_of(info.ty),
            | (AsmRole::Input, _) => self.value_type(info),
        };
        if let Some((bits, _)) = self.integer_type(ty) {
            return match bits {
                | 1 | 8 => Some("b"),
                | 16 => Some("w"),
                | 32 => Some("l"),
                | 64 => Some("q"),
                | _ => None,
            };
        }
        if self.pointer_target(ty).is_some() {
            return Some("q");
        }
        let size = self.types.layout(ty).map(|layout| layout.size);
        match self.types.nodes[ty.index] {
            | TypeKind::Scalar(Scalar::Float) => Some("s"),
            | TypeKind::Scalar(Scalar::Double) => Some("l"),
            // `long double` is the x87 format, or `double` on MSVC.
            | TypeKind::Scalar(Scalar::LongDouble) => Some(if size == Some(8) { "l" } else { "t" }),
            | TypeKind::Tag(_) | TypeKind::Array(..)
                if matches!(
                    operand.kind,
                    AsmOperandKind::Memory | AsmOperandKind::Register(_)
                ) =>
                match size {
                    | Some(1) => Some("b"),
                    | Some(2) => Some("w"),
                    | Some(4) => Some("l"),
                    | Some(8) => Some("q"),
                    | _ => None,
                },
            | _ => None,
        }
    }

    /// Each operand's constraint alternatives, parsed. Every operand of a
    /// statement has the same number of alternatives, as GCC requires.
    /// Whether the target is WebAssembly, whose constraints are Clang's
    /// generic ones and whose clobbers name no register.
    fn wasm_assembly(&self) -> bool {
        self.context.configuration.target().is_wasm()
    }

    fn assembly_constraints(
        &mut self,
        asm: &'tu Asm<'tu>,
    ) -> Option<ArenaVec<'s, &'s [Constraint<'tu>]>> {
        let mut parsed = ArenaVec::with_capacity_in(asm.operands.len(), self.scratch);
        let mut valid = true;
        for operand in asm.operands {
            let Some(text) = self.assembly_string(operand.constraint) else {
                valid = false;
                continue;
            };
            let parsed_text = if self.wasm_assembly() && !constraints::generic(text) {
                Err(ConstraintFault::Invalid)
            } else {
                constraints::parse(text, operand.output, self.scratch)
            };
            match parsed_text {
                | Ok(alternatives) => parsed.push(alternatives),
                | Err(fault) => {
                    let fault = match fault {
                        | ConstraintFault::MissingOutputModifier => AsmFault::OutputModifier,
                        | ConstraintFault::Invalid if operand.output => AsmFault::OutputConstraint,
                        | ConstraintFault::Invalid => AsmFault::InputConstraint,
                    };
                    self.assembly_error(
                        fault,
                        operand.constraint.source_vectors,
                        Some(operand.constraint.contents),
                    );
                    valid = false;
                },
            }
        }
        if !valid {
            return None;
        }
        if let Some(first) = parsed.first()
            && let Some(index) = parsed.iter().position(|other| other.len() != first.len())
        {
            let constraint = asm.operands[index].constraint;
            self.assembly_error(
                AsmFault::Alternatives,
                constraint.source_vectors,
                Some(constraint.contents),
            );
            return None;
        }
        Some(parsed)
    }

    /// Picks the first constraint alternative in which every operand has a
    /// location, as GCC picks one alternative for the whole statement, and
    /// records the value conversion of each operand read from a register.
    /// When no alternative fits, the first one's fault is reported.
    ///
    /// An alternative whose x87 operands break a register-stack rule is
    /// passed over while another fits: with `"=t,m" (s) : "t,t" (a) :
    /// "st"` the first would put the output in the clobbered `%st`, so GCC
    /// and Clang take the memory output. One that breaks only a rule GCC's
    /// allocator decides ([`X87Fault::certain`]) comes before one that
    /// breaks a certain rule, and the first alternative with a location
    /// for every operand is the last resort, whose fault
    /// [`Self::check_x87_stack`] reports.
    /// GNU extension: GCC manual, "Multiple Alternative Constraints" and
    /// "x86 Floating-Point asm Operands".
    fn assembly_operands(
        &mut self,
        asm: &'tu Asm<'tu>,
        names: &[Option<&str>],
        outputs: usize,
        constraints: &[&[Constraint<'tu>]],
        x87_clobbers: u8,
    ) -> Option<&'tu [AsmOperandFacts<'tu>]> {
        for operand in asm.operands {
            if self
                .types
                .unanalyzed(self.expression_info(operand.expression).ty)
            {
                return None;
            }
        }
        let alternatives = constraints.first().map_or(1, |first| first.len());
        let mut kinds = ArenaVec::with_capacity_in(asm.operands.len(), self.scratch);
        let mut first_fault = None;
        // The best alternative so far and how its x87 operands fare: 0
        // without a fault, 1 with one GCC's allocator decides, 2 with a
        // certain one.
        let mut chosen: Option<(usize, u8)> = None;
        for column in 0..alternatives {
            kinds.clear();
            match self.alternative(asm, names, outputs, constraints, column, &mut kinds) {
                | Ok(()) => {
                    let places = kinds.iter().zip(constraints).map(|(&kind, alternatives)| {
                        let constraint = &alternatives[column];
                        (kind, constraint.role, constraint.early_clobber)
                    });
                    let rank = match x87_fault(places, x87_clobbers) {
                        | None => 0,
                        | Some(fault) if !fault.certain() => 1,
                        | Some(_) => 2,
                    };
                    if chosen.is_none_or(|(_, best)| rank < best) {
                        chosen = Some((column, rank));
                    }
                    if rank == 0 {
                        break;
                    }
                },
                | Err(fault) => _ = first_fault.get_or_insert(fault),
            }
        }
        let Some((column, _)) = chosen else {
            let (fault, source, name) = first_fault?;
            self.assembly_error(fault, source, name);
            return None;
        };
        // `kinds` holds the last alternative tried.
        kinds.clear();
        self.alternative(asm, names, outputs, constraints, column, &mut kinds)
            .ok()?;
        let tu = self.context.tu_arena();
        let mut operands = ArenaVec::with_capacity_in(asm.operands.len(), tu);
        for ((operand, &kind), alternatives) in asm.operands.iter().zip(&kinds).zip(constraints) {
            let constraint = alternatives[column];
            let role = constraint.role?;
            // Lowering reads an operand in a register, or a `+` one, through
            // its value conversion; a memory operand stays an lvalue, and so
            // does a `+` aggregate, whose bytes lowering loads.
            let read = match role {
                | AsmRole::Output => false,
                | AsmRole::Update =>
                    kind != AsmOperandKind::Memory
                        && !self.byte_aggregate(self.expression_info(operand.expression).ty),
                | AsmRole::Input => matches!(
                    kind,
                    AsmOperandKind::Register(_)
                        | AsmOperandKind::Tied(_)
                        | AsmOperandKind::Immediate { symbolic: true }
                ),
            };
            if read {
                let info = self.expression_info(operand.expression);
                // GNU: GCC gives a `+` operand of a hardbool type its stored
                // pattern, unchecked, as the output replaces the pattern.
                if role == AsmRole::Update && self.types.hardbool(info.ty).is_some() {
                    let pattern = self.value_type_of(info.ty);
                    self.convert(operand.expression, pattern, ConversionKind::Lvalue);
                } else {
                    _ = self.converted(info);
                }
            }
            operands.push(AsmOperandFacts {
                expression: operand.expression,
                role,
                kind,
                constraint: operand.constraint.contents,
                early_clobber: constraint.early_clobber,
            });
        }
        Some(operands.leak())
    }

    /// The location of every operand under alternative `column`, or the
    /// fault, its provenance and the name it reports of the first operand
    /// without one. A tied input needs its output in a register.
    fn alternative(
        &mut self,
        asm: &'tu Asm<'tu>,
        names: &[Option<&str>],
        outputs: usize,
        constraints: &[&[Constraint<'tu>]],
        column: usize,
        kinds: &mut ArenaVec<'_, AsmOperandKind>,
    ) -> Result<(), (AsmFault, SourceVectors, Option<StringCacheId>)> {
        for (operand, alternatives) in asm.operands.iter().zip(constraints) {
            let constraint = &alternatives[column];
            // GCC names a read-only variable; another read-only lvalue is
            // only an invalid one here.
            let at_expression = |fault| match (fault, variable_name(operand.expression)) {
                | (AsmFault::ReadOnlyVariable, Some(name)) =>
                    (fault, operand.expression.source_vectors, Some(name)),
                | (AsmFault::ReadOnlyVariable, None) => (
                    AsmFault::OutputLvalue,
                    operand.expression.source_vectors,
                    None,
                ),
                | _ => (fault, operand.expression.source_vectors, None),
            };
            let at_constraint = |fault| {
                (
                    fault,
                    operand.constraint.source_vectors,
                    Some(operand.constraint.contents),
                )
            };
            let info = self.expression_info(operand.expression);
            let kind = if constraint.role.is_some_and(AsmRole::writes) {
                // GCC refuses a string literal, a read-only array, as an
                // output ("read-only location used as 'asm' output");
                // Clang takes it as memory.
                if self.context.configuration.compiler_identity()
                    == crate::configuration::CompilerIdentity::Gcc
                    && string_literal(operand.expression)
                {
                    return Err(at_expression(AsmFault::OutputLvalue));
                }
                self.output_location(info, constraint)
                    .map_err(at_expression)?
            } else if let Some(tie) = constraint.tied {
                let output = match tie {
                    | Tie::Number(number) => usize::try_from(number).ok().filter(|&n| n < outputs),
                    | Tie::Name(name) => names[..outputs]
                        .iter()
                        .position(|&known| known == Some(name)),
                };
                // A `+` output is already an input of its own; GCC and Clang
                // refuse a second input tied to it.
                if output.is_some_and(|output| {
                    constraints[output]
                        .get(column)
                        .is_some_and(|tied| tied.role == Some(AsmRole::Update))
                }) {
                    // GCC reports the statement, Clang the constraint.
                    return Err(
                        if self.context.configuration.compiler_identity().rules() == RuleSet::Gcc {
                            (AsmFault::TiedUpdate, asm.source_vectors, None)
                        } else {
                            at_constraint(AsmFault::TiedUpdate)
                        },
                    );
                }
                let output = output
                    .filter(|&output| {
                        matches!(
                            kinds.get(output),
                            Some(AsmOperandKind::Register(
                                AsmRegisterClass::General(_)
                                    | AsmRegisterClass::Sse
                                    | AsmRegisterClass::Vector { .. }
                                    | AsmRegisterClass::Other(_)
                            ))
                        )
                    })
                    .ok_or_else(|| at_constraint(AsmFault::TiedOperand))?;
                self.tied_location(asm, output, info)
                    .map_err(at_expression)?
            } else {
                self.input_location(info, constraint)
                    .map_err(at_expression)?
            };
            kinds.push(kind);
        }
        Ok(())
    }

    /// An output's location: a flag, a register when the constraint allows
    /// one and the lvalue's type fits it, else its memory. An array,
    /// structure or union takes a register of its size, which holds its
    /// bytes, when the constraint allows no memory.
    /// C99: §6.5.16p2, p. 91; PDF p. 103 (a modifiable lvalue).
    /// GNU extension: GCC manual, "Extended Asm", "Output Operands" (an
    /// output is an lvalue).
    fn output_location(
        &mut self,
        info: ExpressionInfo<'tu>,
        constraint: &Constraint<'_>,
    ) -> Result<AsmOperandKind, AsmFault> {
        // GCC and Clang take a whole array, which no assignment may modify,
        // as an output: the statement writes its bytes, even when the array
        // is incomplete or its elements have const members. An array of
        // const-qualified elements stays read-only.
        let array = info.category == ValueCategory::Lvalue && {
            let mut element = info.ty;
            while let TypeKind::Array(inner, _) = self.types.nodes[element.index] {
                element = inner;
            }
            element != info.ty
                && !element.qualifiers.contains(TypeQualifiers::CONST)
                && !info.ty.qualifiers.contains(TypeQualifiers::CONST)
        };
        if info.category != ValueCategory::ModifiableLvalue && !array {
            // An object that is const or has a const member.
            let read_only = info.category == ValueCategory::Lvalue && self.contains_const(info.ty);
            return Err(if read_only {
                AsmFault::ReadOnlyVariable
            } else {
                AsmFault::OutputLvalue
            });
        }
        if let Some(condition) = constraint.flag {
            if self.integer_type(info.ty).is_none() {
                return Err(AsmFault::OperandType);
            }
            return Ok(AsmOperandKind::Flag(condition));
        }
        if let Some(class) = self.assembly_register_class(info.ty, constraint) {
            return Ok(AsmOperandKind::Register(class));
        }
        if constraint.memory {
            if !addressable(info) {
                return Err(AsmFault::OutputLvalue);
            }
            // GCC's front end makes the object of an operand that must be
            // in memory addressable.
            if constraint.general == 0 && constraint.sse.is_none() && constraint.other.is_none() {
                self.note_gcc_addressable(info.expression);
            }
            return Ok(AsmOperandKind::Memory);
        }
        if self.impossible_register(info.ty, constraint) {
            return Err(AsmFault::ImpossibleOutput);
        }
        Err(AsmFault::OperandType)
    }

    /// An input's location: an immediate for a constant the constraint
    /// allows, else a register, else the lvalue's memory.
    /// C99: §6.6p6, p. 95; PDF p. 107 (integer constant expressions).
    fn input_location(
        &mut self,
        info: ExpressionInfo<'tu>,
        constraint: &Constraint<'_>,
    ) -> Result<AsmOperandKind, AsmFault> {
        let integer = info
            .integer
            .filter(|_| info.ice)
            .and_then(super::Integer::to_i128);
        let value = self.value_type(info);
        let register = self.assembly_register_class(value, constraint);
        let generic = constraint.immediate;
        let ranged = constraint.ranges != 0;
        if let Some(value) = integer {
            let in_range = constraints::RANGES
                .iter()
                .enumerate()
                .any(|(bit, (_, allows))| constraint.ranges & (1 << bit) != 0 && allows(value));
            // `g` and `X` also allow a register, which a constant that no
            // instruction encodes as an immediate takes instead.
            let encodable = register.is_none() || i32::try_from(value).is_ok();
            if (generic.is_some() && encodable) || in_range {
                return Ok(AsmOperandKind::Immediate { symbolic: false });
            }
        }
        // A function designator, and an array of static storage duration
        // such as a string literal, decay to an address constant (§6.6p9),
        // which GCC and Clang take as a symbolic immediate.
        let address = matches!(info.constant, ConstantClass::Address)
            || info.category == ValueCategory::FunctionDesignator
            || (info.static_address
                && matches!(self.types.nodes[info.ty.index], TypeKind::Array(..)));
        if generic == Some(true) && register.is_none() && address {
            return Ok(AsmOperandKind::Immediate { symbolic: true });
        }
        if let Some(class) = register {
            return Ok(AsmOperandKind::Register(class));
        }
        if constraint.memory {
            if !addressable(info) {
                return Err(AsmFault::InputLvalue);
            }
            // GCC's front end makes the object of an operand that must be
            // in memory addressable.
            if constraint.general == 0 && constraint.sse.is_none() && constraint.other.is_none() {
                self.note_gcc_addressable(info.expression);
            }
            return Ok(AsmOperandKind::Memory);
        }
        if self.impossible_register(value, constraint) {
            return Err(AsmFault::ImpossibleInput);
        }
        if generic.is_some() || ranged {
            return Err(if integer.is_some() {
                AsmFault::ImmediateRange
            } else {
                AsmFault::ImmediateRequired
            });
        }
        Err(AsmFault::OperandType)
    }

    /// An input tied to `output`, which must be in a register: both are
    /// integers or pointers, whose register holds the input widened or
    /// narrowed to the output's width as in GCC, or both are floating of one
    /// width, or both have one type (as two x87 `long double`s).
    fn tied_location(
        &mut self,
        asm: &'tu Asm<'tu>,
        output: usize,
        info: ExpressionInfo<'tu>,
    ) -> Result<AsmOperandKind, AsmFault> {
        let output_info = self.expression_info(asm.operands[output].expression);
        let value = self.value_type(info);
        let input = self.assembly_register_bits(value);
        let target = self.assembly_register_bits(output_info.ty);
        let fits = match (input, target) {
            | (Some((bits, float)), Some((target, target_float))) =>
                float == target_float && (!float || bits == target),
            | _ =>
                value == self.value_type_of(output_info.ty)
                    && (self.arithmetic(value)
                        || self.sse_quadword(value)
                        || self.wide_vector(value)),
        };
        if !fits {
            return Err(AsmFault::TiedType);
        }
        u32::try_from(output)
            .map(AsmOperandKind::Tied)
            .map_err(|_| AsmFault::TiedOperand)
    }

    /// Rejects a clobber of a register an operand's constraint names alone:
    /// the operand and the clobber would need the same register.
    fn check_clobber_conflicts(
        &mut self,
        asm: &'tu Asm<'tu>,
        operands: &[AsmOperandFacts<'tu>],
        clobbers: AsmClobbers,
    ) -> bool {
        for (operand, facts) in asm.operands.iter().zip(operands) {
            // A register variable's operand takes its register, as GCC
            // and Clang reject when the statement also clobbers it; a
            // global register variable's as a local one's. GCC 13.3 also
            // rejects an input tied to an output (`"0" (x)`), which Clang
            // 18 accepts.
            let gcc = self.context.configuration.compiler_identity().rules() == RuleSet::Gcc;
            let placed = match facts.kind {
                | AsmOperandKind::Register(AsmRegisterClass::General(_)) => true,
                | AsmOperandKind::Tied(_) => gcc,
                | _ => false,
            };
            let mut expression = facts.expression;
            while let crate::translation_phases::parsing::syntax::ExpressionType::Parenthesized {
                expression: inner,
            } = expression.kind
            {
                expression = inner;
            }
            // Under GCC's rules an SSE register variable conflicts with a
            // clobber of any width of its register (`"xmm3"` for a variable
            // in `%ymm3`, one hard register); Clang checks only the general
            // registers' names and passes the rest to LLVM.
            let sse_placed = gcc
                && matches!(
                    facts.kind,
                    AsmOperandKind::Register(
                        AsmRegisterClass::Sse | AsmRegisterClass::Vector { .. }
                    ) | AsmOperandKind::Tied(_)
                );
            if sse_placed
                && let Some(binding) = self.expression_info(expression).binding
                && let Some(&register) = self.sse_register_variables.get(&binding)
                && clobbers.sse & (1 << register) != 0
            {
                // GCC reports the statement, Clang the operand.
                let source = if gcc {
                    asm.source_vectors
                } else {
                    operand.expression.source_vectors
                };
                self.assembly_error(
                    AsmFault::RegisterVariableClobbered,
                    source,
                    variable_name(expression),
                );
                return false;
            }
            if placed && let Some(binding) = self.expression_info(expression).binding {
                let register = self.register_variables.get(&binding).copied().or(
                    match self.global_register_of(binding) {
                        | Some(super::RegisterVariable::General(register)) => Some(register),
                        | _ => None,
                    },
                );
                let source = operand.expression.source_vectors;
                match register {
                    | Some(register) if clobbers.general & (1 << register) != 0 => {
                        // GCC reports the statement, Clang the clobber.
                        let at = if gcc {
                            asm.source_vectors
                        } else {
                            self.general_clobber(asm, register).unwrap_or(source)
                        };
                        self.assembly_error(
                            AsmFault::RegisterVariableClobbered,
                            at,
                            variable_name(expression),
                        );
                        return false;
                    },
                    | Some(_) => {},
                    // A later declaration may make the object a global
                    // register variable in a clobbered register.
                    | None => {
                        let data = self.bindings[binding];
                        if data.kind == super::BindingKind::Object
                            && data.linkage != super::Linkage::None
                            && clobbers.general != 0
                        {
                            self.global_register_clobbers
                                .push((binding, clobbers.general, source));
                        }
                    },
                }
            }
            if let AsmOperandKind::Register(AsmRegisterClass::General(mask)) = facts.kind
                && mask.is_power_of_two()
                && clobbers.general & mask != 0
            {
                self.assembly_error(
                    AsmFault::ClobberConflict,
                    operand.constraint.source_vectors,
                    Some(operand.constraint.contents),
                );
                return false;
            }
        }
        true
    }

    /// Reports the operands of a linked object that a declaration after
    /// their statement made a global register variable in a register the
    /// statement clobbers, as GCC 13.3 rejects `extern long x;`, the
    /// statement, then `register long x asm ("r12");`.
    /// GNU extension: GCC manual, "Global Register Variables".
    pub(super) fn check_late_register_clobbers(&mut self) {
        for index in 0..self.global_register_clobbers.len() {
            let (binding, clobbers, source) = self.global_register_clobbers[index];
            if let Some(super::RegisterVariable::General(register)) =
                self.global_register_of(binding)
                && clobbers & (1 << register) != 0
            {
                let name = self.bindings[binding].name.name;
                self.assembly_error(AsmFault::RegisterVariableClobbered, source, Some(name));
            }
        }
    }

    /// The x87 registers the statement clobbers, read before the operands'
    /// alternatives are chosen; [`Self::check_assembly`] reports a clobber
    /// that names no register afterwards.
    fn x87_clobbers(&self, asm: &'tu Asm<'tu>) -> u8 {
        self.clobbers_of(asm).x87
    }

    /// Where the first clobber of general register `register` is written.
    fn general_clobber(&self, asm: &'tu Asm<'tu>, register: u8) -> Option<SourceVectors> {
        asm.clobbers.iter().find_map(|token| {
            let TokenType::String(StringTokenType::String(id)) = token.kind else {
                return None;
            };
            let name = self.context.literal_text_in(self.scratch, id, false)?;
            let mut clobbers = AsmClobbers::default();
            _ = registers::clobber(
                name,
                self.context.configuration.compiler_identity().rules(),
                &mut clobbers,
            );
            (clobbers.general & (1 << register) != 0).then_some(token.source_vectors)
        })
    }

    /// The registers the statement's clobbers name, read before the
    /// operands' alternatives are chosen.
    fn clobbers_of(&self, asm: &'tu Asm<'tu>) -> AsmClobbers {
        let mut clobbers = AsmClobbers::default();
        for token in asm.clobbers {
            if let TokenType::String(StringTokenType::String(id)) = token.kind
                && let Some(name) = self.context.literal_text_in(self.scratch, id, false)
            {
                _ = registers::clobber(
                    name,
                    self.context.configuration.compiler_identity().rules(),
                    &mut clobbers,
                );
            }
        }
        clobbers
    }

    /// Checks the x87 operands (`t`, `u`, `f`) against GCC's register-stack
    /// rules, under the GCC identity: Clang's front end takes every such
    /// statement and leaves the rules to LLVM's code generator.
    /// GNU extension: GCC manual, "x86 Floating-Point asm Operands".
    fn check_x87_stack(
        &mut self,
        asm: &'tu Asm<'tu>,
        operands: &[AsmOperandFacts<'tu>],
        clobbers: AsmClobbers,
    ) -> bool {
        if self.context.configuration.compiler_identity()
            != crate::configuration::CompilerIdentity::Gcc
        {
            return true;
        }
        let places = operands
            .iter()
            .map(|facts| (facts.kind, Some(facts.role), facts.early_clobber));
        // A fault GCC reports at some optimization levels only is no
        // error: GCC accepts the statement, and so did the LLVM back end.
        let Some(fault) = x87_fault(places, clobbers.x87).filter(|fault| fault.certain()) else {
            return true;
        };
        let (fault, operand) = match fault {
            | X87Fault::Impossible(operand) => (AsmFault::X87Impossible, Some(operand)),
            | X87Fault::OutputClass(operand) => (AsmFault::X87OutputClass, Some(operand)),
            | X87Fault::OutputsNotAtTop => (AsmFault::X87Outputs, None),
            | X87Fault::PoppedNotAtTop => (AsmFault::X87Popped, None),
            | X87Fault::UsedNotAtTop => (AsmFault::X87Used, None),
            | X87Fault::EarlyClobber(operand) => (AsmFault::X87EarlyClobber, Some(operand)),
            | X87Fault::SharedInput(_) | X87Fault::FloatingInput(_) => return true,
        };
        match operand.and_then(|operand| asm.operands.get(operand as usize)) {
            | Some(operand) => self.assembly_error(
                fault,
                operand.constraint.source_vectors,
                Some(operand.constraint.contents),
            ),
            | None => self.assembly_error(fault, asm.source_vectors, None),
        }
        false
    }

    /// The register class a value of type `ty` takes under `constraint`, if
    /// the constraint allows registers and the value fits one: an integer or
    /// pointer of at most 64 bits, a `float` or `double`, or an array,
    /// structure or union of 1, 2, 4 or 8 bytes when the constraint allows
    /// no memory, which it takes instead, as Clang does.
    fn assembly_register_class(
        &self,
        ty: TypeId,
        constraint: &Constraint<'_>,
    ) -> Option<AsmRegisterClass> {
        let ty = self.value_type_of(ty);
        if constraint.memory && self.byte_aggregate(ty) {
            return None;
        }
        if constraint.general != 0 && self.assembly_register_bits(ty).is_some() {
            return Some(AsmRegisterClass::General(constraint.general));
        }
        if constraint.sse.is_some()
            && (self.assembly_register_bits(ty).is_some() || self.sse_quadword(ty))
        {
            return Some(AsmRegisterClass::Sse);
        }
        if constraint.sse.is_some() && self.wide_vector(ty) {
            return Some(AsmRegisterClass::Vector {
                extended: constraint.sse == Some(constraints::SseRegisters::Extended),
            });
        }
        let arithmetic = self.arithmetic(ty) || self.pointer_target(ty).is_some();
        constraint
            .other
            .filter(|_| arithmetic)
            .map(AsmRegisterClass::Other)
    }

    /// The bits of a value a register holds and whether it is floating:
    /// integers and pointers of at most 64 bits, `float` and `double`, and
    /// the bytes of an array, structure or union of 1, 2, 4 or 8 bytes, which
    /// a register holds as the integer of that size, as GCC and Clang move
    /// it.
    fn assembly_register_bits(&self, ty: TypeId) -> Option<(u32, bool)> {
        let ty = self.value_type_of(ty);
        if self.byte_aggregate(ty) {
            return self
                .types
                .layout(ty)
                .filter(|layout| matches!(layout.size, 1 | 2 | 4 | 8))
                .and_then(|layout| u32::try_from(layout.size * 8).ok())
                .map(|bits| (bits, false));
        }
        if let Some((bits, _)) = self.integer_type(ty) {
            return (bits <= 64).then_some((bits.max(8), false));
        }
        if self.pointer_target(ty).is_some() {
            return Some((64, false));
        }
        match self.types.nodes[ty.index] {
            | TypeKind::Scalar(Scalar::Float) => Some((32, true)),
            | TypeKind::Scalar(Scalar::Double) => Some((64, true)),
            | _ => None,
        }
    }

    /// Whether a value of type `ty` fills an SSE register's 16 bytes, which
    /// GCC and Clang move whole into one (`movdqa`, `movaps`): `__int128`,
    /// `__float128`, `_Decimal128` and a vector of 16 bytes; for GCC also
    /// an array, structure or union of 16 bytes (`movdqu`), which Clang
    /// refuses.
    /// GNU extension: GCC manual, "Machine Constraints", x86 family (`x`).
    fn sse_quadword(&self, ty: TypeId) -> bool {
        let ty = self.value_type_of(ty);
        let sixteen = self
            .types
            .layout(ty)
            .is_some_and(|layout| layout.size == 16);
        if !sixteen {
            return false;
        }
        if self.byte_aggregate(ty) {
            return self.context.configuration.compiler_identity().rules() == RuleSet::Gcc;
        }
        self.vector(ty).is_some()
            || self.integer_type(ty).is_some_and(|(bits, _)| bits == 128)
            || matches!(
                self.types.nodes[ty.index],
                TypeKind::Scalar(Scalar::Float128) | TypeKind::Decimal(_)
            )
    }

    /// Whether `ty` is a vector of 32 or 64 bytes, which a `%ymm` or `%zmm`
    /// register holds whole; lowering checks that the function has AVX or
    /// AVX-512F for it.
    /// GNU extension: GCC manual, "Machine Constraints", x86 family (`x`,
    /// `v`).
    fn wide_vector(&self, ty: TypeId) -> bool {
        let ty = self.value_type_of(ty);
        self.vector(ty).is_some()
            && self
                .types
                .layout(ty)
                .is_some_and(|layout| matches!(layout.size, 32 | 64))
    }

    /// Whether `ty` is an array, structure or union, whose object a register
    /// operand moves as its bytes.
    fn byte_aggregate(&self, ty: TypeId) -> bool {
        match self.types.nodes[self.value_type_of(ty).index] {
            | TypeKind::Array(..) => true,
            | TypeKind::Tag(id) => self.types.tags[id].kind != TagKind::Enum,
            | _ => false,
        }
    }

    /// Whether `ty` is an aggregate that no register `constraint` allows
    /// can hold: GCC's "impossible constraint". One of 16 bytes takes two
    /// general registers or an SSE register in GCC and Clang, which bcc
    /// does not model, as it does not for `__int128`.
    fn impossible_register(&self, ty: TypeId, constraint: &Constraint<'_>) -> bool {
        let register =
            constraint.general != 0 || constraint.sse.is_some() || constraint.other.is_some();
        register
            && self.byte_aggregate(ty)
            && !matches!(
                self.types
                    .layout(self.value_type_of(ty))
                    .map(|layout| layout.size),
                Some(1 | 2 | 4 | 8 | 16)
            )
    }

    /// The type of the value an operand's register holds: its lvalue type
    /// without qualifiers and atomicity, or its decayed array or function.
    fn value_type(&mut self, info: ExpressionInfo<'tu>) -> TypeId {
        self.value_conversion(info).0
    }

    fn value_type_of(&self, ty: TypeId) -> TypeId {
        self.types.non_atomic(ty).unqualified()
    }

    /// The text of an ordinary string literal in the statement, or `None`
    /// after reporting a wide or Unicode one.
    pub(super) fn assembly_string(&mut self, token: Token) -> Option<&'tu str> {
        let TokenType::String(StringTokenType::String(id)) = token.kind else {
            if matches!(token.kind, TokenType::String(_)) {
                self.assembly_error(AsmFault::WideString, token.source_vectors, None);
            }
            return None;
        };
        let tu = self.context.tu_arena();
        self.context.literal_text_in(tu, id, false)
    }

    fn assembly_error(
        &mut self,
        fault: AsmFault,
        source: SourceVectors,
        name: Option<StringCacheId>,
    ) {
        self.error(SemanticErrorKind::InvalidAsm(fault), source, name, None);
    }
}

/// The register-stack rule the x87 operands (`t`, `u`, `f`) of a statement
/// break, if any. Each operand is its location, its role and whether it is
/// early-clobber, in operand order; `clobbers` has bit `n` for `%st(n)`.
/// GNU extension: GCC manual, "x86 Floating-Point asm Operands".
fn x87_fault(
    operands: impl Iterator<Item = (AsmOperandKind, Option<AsmRole>, bool)> + Clone,
    clobbers: u8,
) -> Option<X87Fault> {
    let place = |kind| match kind {
        | AsmOperandKind::Register(AsmRegisterClass::Other(b't')) => Some(X87Place::Fixed(0)),
        | AsmOperandKind::Register(AsmRegisterClass::Other(b'u')) => Some(X87Place::Fixed(1)),
        | AsmOperandKind::Register(AsmRegisterClass::Other(b'f')) => Some(X87Place::Any),
        | _ => None,
    };
    let kinds = operands.clone();
    // A `+` operand is an output and an input tied to it.
    let uses = operands
        .enumerate()
        .flat_map(|(index, (kind, role, early_clobber))| {
            let operand = u32::try_from(index).unwrap_or(u32::MAX);
            let read = match kind {
                | AsmOperandKind::Tied(output) => kinds
                    .clone()
                    .nth(output as usize)
                    .and_then(|(tied, ..)| place(tied))
                    .map(|_| X87Place::Tied(output)),
                | kind => place(kind).filter(|_| role == Some(AsmRole::Input)),
            };
            let written = place(kind).filter(|_| role.is_some_and(AsmRole::writes));
            let update = written.filter(|_| role == Some(AsmRole::Update));
            let entry = move |output, place| X87Use {
                operand,
                output,
                early_clobber: output && early_clobber,
                place,
            };
            [
                written.map(|place| entry(true, place)),
                read.or(update.map(|_| X87Place::Tied(operand)))
                    .map(|place| entry(false, place)),
            ]
            .into_iter()
            .flatten()
        });
    X87Plan::new(uses, clobbers).err()
}

/// Whether memory operands can address the lvalue: not a bit-field, a
/// `register` object or a vector element.
/// C99: §6.5.3.2p1, p. 78; PDF p. 90 (the objects `&` may address).
fn addressable(info: ExpressionInfo<'_>) -> bool {
    matches!(
        info.category,
        ValueCategory::Lvalue | ValueCategory::ModifiableLvalue
    ) && info.bit_field.is_none()
        && !info.register
        && !info.vector_element()
}

/// GCC's limit on the operands of one statement.
/// GNU extension: GCC manual, "Extended Asm", "Output Operands".
const MAX_OPERANDS: usize = 30;

/// Why a statement-level `asm` is invalid. The messages follow GCC and
/// Clang.
/// GNU extension: GCC manual, "Extended Asm" and "Constraints for asm
/// Operands".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AsmFault {
    WideString,
    TooManyOperands,
    Alternatives,
    DuplicateName,
    OutputModifier,
    OutputConstraint,
    InputConstraint,
    OutputLvalue,
    InputLvalue,
    ImmediateRequired,
    ImmediateRange,
    OperandType,
    /// An aggregate output whose size no register of its constraint has.
    ImpossibleOutput,
    /// An aggregate input whose size no register of its constraint has.
    ImpossibleInput,
    /// A variable that is const, or has a const member, as an output.
    ReadOnlyVariable,
    TiedOperand,
    /// An input tied to a `+` output, which is an input already.
    TiedUpdate,
    TiedType,
    UnknownRegister,
    ClobberConflict,
    /// A local register variable's register is clobbered too.
    RegisterVariableClobbered,
    Escape,
    OperandNumber,
    OperandName,
    Modifier,
    SizeModifier,
    Dialect,
    /// Two x87 operands need one register, or an x87 output's register is
    /// clobbered.
    X87Impossible,
    /// An x87 output in a class of several registers (`=f`).
    X87OutputClass,
    /// The x87 outputs are not the top of the register stack.
    X87Outputs,
    /// The x87 inputs the statement pops are not the top of the stack.
    X87Popped,
    /// The `t` and `u` inputs are not the top of the stack.
    X87Used,
    /// An x87 output shares its register with an input not tied to it.
    X87EarlyClobber,
}

impl AsmFault {
    /// The short label of the diagnostic.
    pub(super) const fn label(self) -> &'static str {
        match self {
            | Self::WideString => "wide or Unicode string literal",
            | Self::TooManyOperands => "more than 30 operands",
            | Self::Alternatives => "different number of alternatives",
            | Self::DuplicateName => "operand name used before",
            | Self::OutputModifier
            | Self::OutputConstraint
            | Self::InputConstraint
            | Self::TiedOperand => "invalid constraint",
            | Self::TiedUpdate => "matching constraint names a '+' output",
            | Self::OutputLvalue | Self::InputLvalue => "not an addressable lvalue",
            | Self::ReadOnlyVariable => "read-only variable",
            | Self::ImpossibleOutput | Self::ImpossibleInput => "no register has its size",
            | Self::ImmediateRequired | Self::ImmediateRange =>
                "not a constant the constraint allows",
            | Self::OperandType | Self::TiedType => "operand type does not fit the constraint",
            | Self::UnknownRegister => "unknown register",
            | Self::ClobberConflict => "register is clobbered",
            | Self::RegisterVariableClobbered => "the variable's register is clobbered",
            | Self::Escape | Self::OperandNumber | Self::OperandName | Self::Modifier =>
                "invalid template",
            | Self::SizeModifier => "operand has no size suffix",
            | Self::Dialect => "unbalanced dialect alternatives",
            | Self::X87Impossible => "no x87 register is left for it",
            | Self::X87OutputClass => "not a single x87 register",
            | Self::X87Outputs | Self::X87Popped | Self::X87Used =>
                "x87 operands are not the top of the stack",
            | Self::X87EarlyClobber => "output shares an input's x87 register",
        }
    }

    /// The message and note of the diagnostic.
    pub(super) const fn explanation(self) -> (&'static str, &'static str) {
        match self {
            | Self::WideString => (
                "cannot use wide or unicode string literal in 'asm'",
                "GNU Extended Asm: templates, constraints and clobbers are ordinary string \
                 literals",
            ),
            | Self::TooManyOperands => (
                "more than 30 operands in 'asm'",
                "GNU Extended Asm: a statement has at most 30 output and input operands",
            ),
            | Self::Alternatives => (
                "operand constraints for 'asm' differ in number of alternatives",
                "GNU Multiple Alternative Constraints: every operand lists the same number of \
                 comma-separated alternatives, and one alternative is chosen for all of them",
            ),
            | Self::DuplicateName => (
                "duplicate asm operand name",
                "GNU Extended Asm: each [name] names one operand of the statement",
            ),
            | Self::OutputModifier => (
                "output operand constraint lacks '='",
                "GNU Extended Asm: an output constraint starts with '=' (written) or '+' (read \
                 and written)",
            ),
            | Self::OutputConstraint => (
                "invalid output constraint in asm",
                "GNU Constraints for asm Operands: the constraint names x86-64 registers, memory, \
                 or a flag output",
            ),
            | Self::InputConstraint => (
                "invalid input constraint in asm",
                "GNU Constraints for asm Operands: the constraint names x86-64 registers, memory, \
                 immediates or an output to match, and has no '=', '+' or '&'",
            ),
            | Self::OutputLvalue => (
                "invalid lvalue in asm output",
                "C99 §6.5.16p2: an output is a modifiable lvalue, as an assignment's left \
                 operand; a memory output is not a bit-field or register variable",
            ),
            | Self::InputLvalue => (
                "invalid lvalue in asm input for a memory constraint",
                "GNU Constraints for asm Operands: a memory-only input is an lvalue whose address \
                 can be taken",
            ),
            | Self::ImmediateRequired => (
                "constraint expects a constant expression",
                "C99 §6.6p6: 'n' and the x86 range letters take an integer constant expression; \
                 'i' also takes an address constant",
            ),
            | Self::ImmediateRange => (
                "value is out of range for constraint",
                "GNU Machine Constraints: the x86 letters I, J, K, L, M, N, O, e and Z each allow \
                 a range of integers",
            ),
            | Self::OperandType => (
                "invalid type in asm operand for its constraint",
                "GNU Constraints for asm Operands: a register holds an integer or pointer of at \
                 most 64 bits, a float or a double; other types need a memory constraint",
            ),
            | Self::ImpossibleOutput => (
                "impossible constraint in asm: cannot store value into a register",
                "GNU Extended Asm: an array, structure or union in a register is moved as the \
                 integer of its size, which is 1, 2, 4, 8 or 16 bytes; other sizes need a memory \
                 constraint",
            ),
            | Self::ImpossibleInput => (
                "impossible constraint in 'asm'",
                "GNU Extended Asm: a structure or union in a register is moved as the integer of \
                 its size, which is 1, 2, 4, 8 or 16 bytes; other sizes need a memory constraint",
            ),
            | Self::ReadOnlyVariable => (
                "invalid lvalue in asm output",
                "C99 §6.5.16p2: an output is a modifiable lvalue, as an assignment's left \
                 operand; the variable is const or has a const member",
            ),
            | Self::TiedUpdate => (
                "invalid input constraint in asm: the output it matches is read and written",
                "GNU Extended Asm: a '+' output is also an input; no other input may name it in a \
                 matching constraint",
            ),
            | Self::TiedOperand => (
                "invalid matching constraint",
                "GNU Extended Asm: a digit or [name] in an input constraint names an earlier \
                 output operand in a register",
            ),
            | Self::TiedType => (
                "unsupported inline asm: input does not fit its matching output",
                "GNU Extended Asm: a matching input and its output are both integers or pointers, \
                 or both floating of one width",
            ),
            | Self::UnknownRegister => (
                "unknown register name in asm",
                "GNU Clobbers and Scratch Registers: a clobber names an x86-64 register, 'cc' or \
                 'memory'",
            ),
            | Self::RegisterVariableClobbered => (
                "asm-specifier for variable conflicts with asm clobber list",
                "GNU Local Register Variables: the operand lives in its variable's register, \
                 which the statement clobbers",
            ),
            | Self::ClobberConflict => (
                "asm operand has impossible constraints",
                "GNU Clobbers and Scratch Registers: a clobbered register cannot hold an operand",
            ),
            | Self::Escape => (
                "invalid % escape in inline assembly string",
                "GNU Extended Asm: '%' is followed by an operand reference, a modifier and a \
                 reference, '%', '=', '{', '|' or '}'",
            ),
            | Self::OperandNumber => (
                "invalid operand number in inline asm string",
                "GNU Extended Asm: '%N' names an operand and '%lN' a goto label, numbered after \
                 the operands",
            ),
            | Self::OperandName => (
                "unknown symbolic operand name in inline asm string",
                "GNU Extended Asm: '%[name]' names an operand and '%l[name]' a goto label",
            ),
            | Self::Dialect => (
                "unterminated or nested assembly dialect alternative",
                "GNU Extended Asm, Multiple assembler dialects: '{' opens alternatives for AT&T \
                 and Intel syntax separated by '|' and closed by '}'; they do not nest",
            ),
            | Self::SizeModifier => (
                "invalid operand type used with operand code 'z'",
                "GNU x86 Operand Modifiers: 'z' is the instruction suffix of an integer, pointer, \
                 floating or 1-, 2-, 4- or 8-byte memory operand, not of a numeric constant or \
                 flag output",
            ),
            | Self::X87Impossible => (
                X87Fault::Impossible(0).message(),
                "GNU x86 Floating-Point asm Operands: each 't' or 'u' operand has its register to \
                 itself among the inputs and among the outputs, an output's register is not \
                 clobbered, and '=&t' leaves %st to no input",
            ),
            | Self::X87OutputClass => (
                X87Fault::OutputClass(0).message(),
                "GNU x86 Floating-Point asm Operands: an x87 output names the one register it is \
                 in after the statement, 't' (%st) or 'u' (%st(1)), never 'f'",
            ),
            | Self::X87Outputs => (
                X87Fault::OutputsNotAtTop.message(),
                "GNU x86 Floating-Point asm Operands: outputs are pushed by the statement, so \
                 they start at the top of the register stack and skip no register",
            ),
            | Self::X87Popped => (
                X87Fault::PoppedNotAtTop.message(),
                "GNU x86 Floating-Point asm Operands: an input the statement pops (one tied to an \
                 output, or whose register is clobbered) is closer to the top of the register \
                 stack than every input it does not pop",
            ),
            | Self::X87Used => (
                X87Fault::UsedNotAtTop.message(),
                "GNU x86 Floating-Point asm Operands: 't' and 'u' inputs fill the register stack \
                 from its top, so 'u' needs an input in %st",
            ),
            | Self::X87EarlyClobber => (
                X87Fault::EarlyClobber(0).message(),
                "GNU x86 Floating-Point asm Operands: an output in the register of an input that \
                 is not tied to it is written '=&t'; an 'f' input then takes another register",
            ),
            | Self::Modifier => (
                "invalid operand modifier in inline asm string",
                "GNU x86 Operand Modifiers: a, A, b, c, d, g, h, H, k, l, n, p, P, q, t, V, w, x \
                 and z",
            ),
        }
    }
}

/// The identifier `expression` names, inside any parentheses.
fn variable_name(mut expression: &Expression<'_>) -> Option<StringCacheId> {
    use crate::translation_phases::parsing::syntax::ExpressionType;
    while let ExpressionType::Parenthesized { expression: inner } = expression.kind {
        expression = inner;
    }
    match expression.kind {
        | ExpressionType::Identifier(name) => Some(name.name),
        | _ => None,
    }
}

/// Whether `expression`, inside any parentheses, is a string literal.
fn string_literal(mut expression: &Expression<'_>) -> bool {
    use crate::translation_phases::parsing::syntax::ExpressionType;
    while let ExpressionType::Parenthesized { expression: inner } = expression.kind {
        expression = inner;
    }
    matches!(expression.kind, ExpressionType::StringLiteral(_))
}
