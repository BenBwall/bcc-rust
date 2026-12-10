//! The x87 register stack around an inline assembly statement: where each
//! `t`, `u` and `f` operand sits when the template starts, which inputs
//! the template pops itself, and where the outputs sit when it ends.
//!
//! [`X87Plan::new`] applies GCC's rules to the statement's x87 operands
//! and clobbers, and returns the plan or the rule the statement breaks:
//!
//! 1. An input the template pops is tied to an output or has its register
//!    clobbered. An `f` input is never popped by the template.
//! 2. The popped inputs are the top of the stack, and the other `t` and `u`
//!    inputs lie directly below them; `f` inputs lie below those, a later
//!    operand above an earlier one.
//! 3. An output names one register (`=t`, `=u`, never `=f`), and the outputs
//!    are the top of the stack after the statement. An output's register is not
//!    clobbered.
//! 4. An input that is not tied shares no register with an output: the output
//!    is written `=&t`, which only an `f` input can avoid.
//!
//! GCC's verdict on two rules depends on its optimization level, because
//! its allocator decides them: two `t` inputs it proves equal share
//! `%st`, and an `f` input takes whichever register is free. Those faults
//! ([`X87Fault::certain`] is false) are not errors of the source; a back
//! end that cannot place the operands refuses them.
//!
//! For `asm ("fpatan" : "=t" (r) : "0" (x), "u" (y) : "st(1)")` the stack
//! holds `x` above `y` on entry, both are popped (`x` is tied, `%st(1)` is
//! clobbered), and `r` is the top on exit. For `asm ("fucomip %%st(1), %%st"
//! : : "t" (a), "u" (b) : "st")` only `a` is popped, and the compiler pops
//! `b` after the statement.
//!
//! GNU extension: GCC manual, "x86 Floating-Point asm Operands".
//! <https://gcc.gnu.org/onlinedocs/gcc/Extended-Asm.html#x86-Floating-Point-asm-Operands>
//! The rules as GCC checks them are `check_asm_stack_operands` in its
//! `reg-stack.cc`.

/// The registers of the x87 stack, `%st(0)` to `%st(7)`.
pub(crate) const X87_REGISTERS: usize = 8;

/// The x87 stack of one statement: the operands on it when the template
/// starts and when it ends, top first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct X87Plan {
    /// The input operand at each position on entry.
    entry:   [u32; X87_REGISTERS],
    inputs:  u8,
    /// How many inputs, from the top, the template pops.
    popped:  u8,
    /// The output operand at each position on exit.
    exit:    [u32; X87_REGISTERS],
    outputs: u8,
    /// How many outputs replace an input tied to them.
    tied:    u8,
}

impl X87Plan {
    /// The plan of a statement whose x87 operands are `uses`, in operand
    /// order, and whose clobbers name the x87 registers in `clobbers` (bit
    /// `n` is `%st(n)`).
    pub(crate) fn new(
        uses: impl Iterator<Item = X87Use> + Clone,
        clobbers: u8,
    ) -> Result<Self, X87Fault> {
        // The operand each register holds: outputs after the statement,
        // `t`, `u` and tied inputs before it.
        let mut written: [Option<X87Use>; X87_REGISTERS] = [None; X87_REGISTERS];
        let mut read: [Option<X87Use>; X87_REGISTERS] = [None; X87_REGISTERS];
        // A fault GCC reports at some optimization levels only; every
        // certain fault is reported before it.
        let mut uncertain = None;
        // GCC's register allocation fails first ("impossible constraints"):
        // two operands in one register, or an output in a clobbered one.
        for operand in uses.clone().filter(|operand| operand.output) {
            let X87Place::Fixed(register) = operand.place else {
                continue;
            };
            let slot = written
                .get_mut(usize::from(register))
                .ok_or(X87Fault::Impossible(operand.operand))?;
            if slot.is_some() || clobbers & (1 << register) != 0 {
                return Err(X87Fault::Impossible(operand.operand));
            }
            *slot = Some(operand);
        }
        let register_of = |operand: X87Use| match operand.place {
            | X87Place::Fixed(register) => Some(usize::from(register)),
            | X87Place::Tied(output) => written
                .iter()
                .position(|slot| slot.is_some_and(|written| written.operand == output)),
            | X87Place::Any => None,
        };
        for operand in uses.clone().filter(|operand| !operand.output) {
            if operand.place == X87Place::Any {
                continue;
            }
            // A tie to an `=f` output has no register; the output is
            // reported below.
            let Some(register) = register_of(operand) else {
                continue;
            };
            let slot = read
                .get_mut(register)
                .ok_or(X87Fault::Impossible(operand.operand))?;
            let early = matches!(operand.place, X87Place::Fixed(_))
                && written[register].is_some_and(|output| output.early_clobber);
            if early {
                return Err(X87Fault::Impossible(operand.operand));
            }
            match *slot {
                // Two `t` inputs: one register when GCC proves them equal.
                | Some(holder)
                    if matches!(operand.place, X87Place::Fixed(_))
                        && matches!(holder.place, X87Place::Fixed(_)) =>
                    _ = uncertain.get_or_insert(X87Fault::SharedInput(operand.operand)),
                | Some(_) => return Err(X87Fault::Impossible(operand.operand)),
                | None => *slot = Some(operand),
            }
        }
        // Then the stack rules, in the order GCC checks them.
        if let Some(operand) = uses
            .clone()
            .find(|operand| operand.output && operand.place == X87Place::Any)
        {
            return Err(X87Fault::OutputClass(operand.operand));
        }
        let mask = |holds: &dyn Fn(usize) -> bool| {
            (0..X87_REGISTERS).fold(0_u8, |mask, register| {
                mask | (u8::from(holds(register)) << register)
            })
        };
        let top = |mask: u8| mask & mask.wrapping_add(1) == 0;
        let outputs = mask(&|register| written[register].is_some());
        if !top(outputs) {
            return Err(X87Fault::OutputsNotAtTop);
        }
        let popped = mask(&|register| {
            read[register].is_some_and(|input| {
                matches!(input.place, X87Place::Tied(_)) || clobbers & (1 << register) != 0
            })
        });
        if !top(popped) {
            return Err(X87Fault::PoppedNotAtTop);
        }
        let fixed = mask(&|register| read[register].is_some());
        if !top(fixed) {
            return Err(X87Fault::UsedNotAtTop);
        }
        for register in 0..X87_REGISTERS {
            if let (Some(input), Some(output)) = (read[register], written[register])
                && matches!(input.place, X87Place::Fixed(_))
            {
                return Err(X87Fault::EarlyClobber(output.operand));
            }
        }
        let mut plan = Self {
            entry:   [0; X87_REGISTERS],
            inputs:  0,
            popped:  u8::try_from(popped.count_ones()).expect("at most eight registers"),
            exit:    [0; X87_REGISTERS],
            outputs: 0,
            tied:    0,
        };
        for operand in written.iter().map_while(|&slot| slot) {
            plan.exit[usize::from(plan.outputs)] = operand.operand;
            plan.outputs += 1;
        }
        for operand in read.iter().map_while(|&slot| slot) {
            plan.entry[usize::from(plan.inputs)] = operand.operand;
            plan.inputs += 1;
            plan.tied += u8::from(matches!(operand.place, X87Place::Tied(_)));
        }
        // An `f` input takes the first register no other input, clobber or
        // early-clobber output has, as GCC's allocator does without
        // optimization; an output there needed `&`. On the stack the `f`
        // inputs lie below the others, a later operand above an earlier
        // one, as GCC loads them.
        let mut taken = fixed
            | clobbers
            | mask(&|register| written[register].is_some_and(|output| output.early_clobber));
        let any = |operand: &X87Use| !operand.output && operand.place == X87Place::Any;
        let last = usize::from(plan.inputs) + uses.clone().filter(any).count();
        for (index, operand) in uses.filter(any).enumerate() {
            let register = (!taken).trailing_zeros() as usize;
            if register >= X87_REGISTERS || last > X87_REGISTERS || written[register].is_some() {
                return Err(uncertain.unwrap_or(X87Fault::FloatingInput(operand.operand)));
            }
            taken |= 1 << register;
            plan.entry[last - 1 - index] = operand.operand;
        }
        plan.inputs = u8::try_from(last).expect("at most eight registers");
        // The inputs left after the template's pops and the outputs fit
        // the eight registers.
        if usize::from(plan.inputs - plan.popped + plan.outputs) > X87_REGISTERS {
            return Err(X87Fault::Impossible(plan.exit[0]));
        }
        uncertain.map_or(Ok(plan), Err)
    }

    /// The input operands on the stack when the template starts, top
    /// first.
    pub(crate) fn entry(&self) -> &[u32] {
        &self.entry[..usize::from(self.inputs)]
    }

    /// The output operands on the stack when the template ends, top first.
    /// The inputs the template did not pop lie below them.
    pub(crate) fn exit(&self) -> &[u32] {
        &self.exit[..usize::from(self.outputs)]
    }

    /// How many outputs replace an input tied to them. The others are
    /// pushed by the template.
    pub(crate) fn tied(&self) -> usize {
        usize::from(self.tied)
    }

    /// How many inputs remain below the outputs when the template ends,
    /// for the compiler to pop.
    pub(crate) fn remaining(&self) -> usize {
        usize::from(self.inputs - self.popped)
    }

    /// The stack position the template names operand `operand` by: an
    /// output's on exit, an input's on entry.
    pub(crate) fn position(&self, operand: u32) -> Option<u8> {
        self.exit()
            .iter()
            .chain(self.entry())
            .position(|&placed| placed == operand)
            .map(|position| {
                let outputs = usize::from(self.outputs);
                let position = if position < outputs {
                    position
                } else {
                    position - outputs
                };
                u8::try_from(position).expect("at most eight registers")
            })
    }
}

/// One x87 operand of a statement. An operand read and written (`+t`) is
/// an output and an input tied to it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct X87Use {
    /// The operand's number in the statement.
    pub(crate) operand:       u32,
    pub(crate) output:        bool,
    pub(crate) early_clobber: bool,
    pub(crate) place:         X87Place,
}

/// Where a constraint puts an x87 operand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[expect(
    variant_size_differences,
    reason = "A register number is a byte and an operand number a u32; uses are iterated, never \
              stored."
)]
pub(crate) enum X87Place {
    /// `%st(n)`: `t` is `%st(0)` and `u` is `%st(1)`.
    Fixed(u8),
    /// `f`: any register.
    Any,
    /// The register of output operand `N`.
    Tied(u32),
}

/// The rule a statement's x87 operands break, with the operand GCC names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum X87Fault {
    /// Two operands need one register, an output's register is clobbered,
    /// or the operands need more than eight registers.
    Impossible(u32),
    /// An `=f` output.
    OutputClass(u32),
    OutputsNotAtTop,
    PoppedNotAtTop,
    UsedNotAtTop,
    /// The output shares its register with an input that is not tied to
    /// it.
    EarlyClobber(u32),
    /// Two inputs name one register. GCC gives inputs it proves equal one
    /// register and rejects the others, so its verdict depends on its
    /// optimization level (`"t" (a), "t" (a)` is an error at `-O0` only).
    SharedInput(u32),
    /// An `f` input has no register left, or only that of an output
    /// written without `&`. GCC's allocator chooses the register, so its
    /// verdict depends on its optimization level (`"=t" (r) : "f" (x)` is
    /// an error at `-O0` only).
    FloatingInput(u32),
}

impl X87Fault {
    /// Whether GCC reports the fault at every optimization level. The
    /// others are no errors of the source, since GCC accepts the statement
    /// at some level; a back end that cannot place the operands refuses
    /// them.
    pub(crate) const fn certain(self) -> bool {
        !matches!(self, Self::SharedInput(_) | Self::FloatingInput(_))
    }

    /// GCC's message, without the operand number.
    pub(crate) const fn message(self) -> &'static str {
        match self {
            | Self::Impossible(_) | Self::SharedInput(_) =>
                "asm operand has impossible constraints",
            | Self::OutputClass(_) => "output constraint must specify a single register",
            | Self::OutputsNotAtTop => "output registers must be grouped at top of stack",
            | Self::PoppedNotAtTop => "implicitly popped registers must be grouped at top of stack",
            | Self::UsedNotAtTop => "explicitly used registers must be grouped at top of stack",
            | Self::EarlyClobber(_) | Self::FloatingInput(_) =>
                "output operand must use '&' constraint",
        }
    }
}
