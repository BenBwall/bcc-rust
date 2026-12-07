//! Random programs and their oracle for closing the constant queries
//! (`optimizer::resolve_constant_queries`), which runs after every pass
//! list and bisect limit.
//!
//! [`generate_queries`] writes a module whose `@f` branches on `is_constant`
//! queries, alone or in chains and diamonds of joins, among ordinary
//! branches (on values the program reads, and on conditions `fold` decides),
//! counted loops and switches, with values used across the joins. `main`
//! calls `@f` with constants, which the inliner substitutes so that some
//! queries become true, and with values loaded from a global, which keep
//! them false.
//!
//! A query may be answered either way, so every arm of a query's branch is
//! the same program: the generator replays its random state for each arm
//! and writes the arms' values in different but equal forms (a constant
//! once as itself and once as `x ^ x` plus it; a sum once as `a - (0 -
//! b)`). Each arm prints the same, and only the answer tells which runs.
//! Nothing traps and nothing is poison: there are no divisions and no
//! flags, and shifts are by less than the width.
//!
//! A guard calls the undefined `@missing` behind a branch that a chain of
//! joins below a query decides once the query is answered; closing must
//! remove it, as it must let such a program link.
//!
//! [`check_queries`] runs the text in the interpreter, which answers every
//! query false, as the reference; then it optimizes a copy under every
//! bisect limit of the default pipeline from 0 to the full count, and under
//! each pass list of no pass, one pass, or `inline` and one pass. Each copy
//! has its queries closed, must verify, must leave no query, and must print
//! and return the same; where no pass rewrote the guards' joins first, no
//! call of `@missing` may be left reachable.

use std::fmt::Write as _;

use super::{
    generate::Rng,
    oracle::{
        observe,
        observe_text,
        verify_errors,
    },
};
use crate::{
    ir::{
        ControlFlowGraph,
        DominatorTree,
        InstData,
        Module,
        Profile,
        parse_module,
    },
    optimizer::{
        OptimizerOptions,
        Pass,
        PassList,
        optimize,
        resolve_constant_queries,
    },
    util::bump::Bump,
};

/// What checking one seed gave: the optimizations run, or the first
/// failure.
pub(super) fn check_queries(seed: u64) -> Result<QueryRuns, String> {
    let text = generate_queries(seed);
    let reference = observe_text(&text);
    if let Err(trap) = &reference.result {
        return Err(format!(
            "seed {seed:#x}: the reference traps: {trap}\n{text}"
        ));
    }
    let mut runs = QueryRuns::default();
    let full = closed(&text, None, None, false)
        .map_err(|problem| format!("seed {seed:#x}, default pipeline: {problem}\n{text}"))?;
    runs.rewrites = full.rewrites;
    let mut check = |passes: Option<&[Pass]>, limit: Option<u64>| {
        // The guards' chains of joins stay as written, for closing to decide,
        // unless a pass that rewrites branches ran first: `fold` may make
        // the query's block unreachable, and `simplify-cfg` may thread its
        // arm past the inner joins, whose values no answer then decides.
        // Deciding those is the passes' work, not closing's.
        let guarded = limit == Some(0)
            || passes.is_some_and(|passes| !passes.iter().any(|pass| BRANCHING.contains(pass)));
        let run = closed(&text, passes, limit, guarded).and_then(|run| {
            run.observation.refines(&reference)?;
            Ok(run)
        });
        runs.runs += 1;
        if let Ok(run) = &run {
            runs.closed_true += run.answers[1];
            runs.closed_false += run.answers[0];
            runs.guards_removed += u64::from(run.guards_removed);
        }
        run.map(|_| ()).map_err(|problem| {
            let passes = passes.map_or_else(
                || "the default pipeline".to_string(),
                |passes| format!("--passes={}", pass_names(passes)),
            );
            let limit =
                limit.map_or_else(String::new, |limit| format!(" --opt-bisect-limit={limit}"));
            format!("seed {seed:#x}, {passes}{limit}: {problem}\nthe original:\n{text}")
        })
    };
    for limit in 0..=full.rewrites {
        check(None, Some(limit))?;
    }
    check(Some(&[]), None)?;
    for pass in Pass::ALL {
        check(Some(&[pass]), None)?;
        if pass != Pass::Inline {
            check(Some(&[Pass::Inline, pass]), None)?;
        }
    }
    Ok(runs)
}

/// The passes that rewrite branches or the joins they lead to.
const BRANCHING: [Pass; 5] = [
    Pass::Fold,
    Pass::Combine,
    Pass::SimplifyCfg,
    Pass::Sccp,
    Pass::KnownBits,
];

/// What the checks of one seed ran.
#[derive(Debug, Default)]
pub(super) struct QueryRuns {
    /// The optimized copies run.
    pub(super) runs:           u64,
    /// The rewrites the default pipeline applied.
    pub(super) rewrites:       u64,
    /// The queries closing answered true, over every run.
    pub(super) closed_true:    u64,
    /// The queries closing answered false, over every run.
    pub(super) closed_false:   u64,
    /// The runs where closing removed a reachable call of `@missing`.
    pub(super) guards_removed: u64,
}

/// One optimized and closed copy and what it did.
struct Closed {
    observation:    super::oracle::Observation,
    rewrites:       u64,
    /// The queries closing answered false and true.
    answers:        [u64; 2],
    /// Whether closing removed a reachable call of `@missing`.
    guards_removed: bool,
}

/// Optimizes `text` with `passes` (the default pipeline if `None`) and at
/// most `limit` rewrites, closes its queries, verifies it, and runs it.
/// With `guarded`, no call of `@missing` may be left reachable.
fn closed(
    text: &str,
    passes: Option<&[Pass]>,
    limit: Option<u64>,
    guarded: bool,
) -> Result<Closed, String> {
    let arena = Bump::new();
    let mut module = parse_module(&arena, text).map_err(|error| error.to_string())?;
    let mut options = OptimizerOptions::default();
    options.passes = passes.map(|passes| PassList::new(passes).expect("a short pass list"));
    options.verify_each = true;
    options.bisect_limit = limit;
    let scratch = Bump::new();
    let report = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let report = optimize(&mut module, &options, &scratch);
        let before = module.to_string();
        let guarded_before = calls_missing(&module);
        resolve_constant_queries(&mut module, &scratch);
        (report, before, guarded_before)
    }))
    .map_err(|payload| {
        let message = payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(ToString::to_string))
            .unwrap_or_default();
        format!("the optimizer panicked: {message}")
    })?;
    let (report, before, guarded_before) = report;
    let printed = module.to_string();
    let errors = verify_errors(&module, Profile::PreAbi);
    if !errors.is_empty() {
        return Err(format!(
            "the closed module does not verify:\n{errors}{printed}\nbefore closing:\n{before}"
        ));
    }
    if printed.contains("is_constant") {
        return Err(format!("a query is left open:\n{printed}"));
    }
    let guarded_after = calls_missing(&module);
    if guarded && guarded_after {
        return Err(format!(
            "a call of @missing that closing decides is left:\n{printed}\nbefore \
             closing:\n{before}"
        ));
    }
    Ok(Closed {
        observation:    observe(&module),
        rewrites:       report.transformations(),
        answers:        answers(&before),
        guards_removed: guarded_before && !guarded_after,
    })
}

/// How many queries in the module text `text` closing answers false and
/// true: true where the operand is an integer constant.
fn answers(text: &str) -> [u64; 2] {
    let mut answers = [0, 0];
    let mut constants = std::collections::HashSet::new();
    for line in text.lines() {
        if line.starts_with("function ") {
            constants.clear();
        }
        let Some((value, definition)) = line.trim().split_once(" = ") else {
            continue;
        };
        if definition.starts_with("iconst.") {
            _ = constants.insert(value);
        } else if let Some(operand) = definition.strip_prefix("is_constant ") {
            answers[usize::from(constants.contains(operand))] += 1;
        }
    }
    answers
}

/// Whether a reachable block of `module` calls `@missing`.
fn calls_missing(module: &Module<'_>) -> bool {
    let Some((missing, _)) = module
        .functions()
        .find(|(_, function)| function.name == "missing")
    else {
        return false;
    };
    module.functions().any(|(_, function)| {
        let Some(body) = &function.body else {
            return false;
        };
        let scratch = Bump::new();
        let cfg = ControlFlowGraph::compute(body, &scratch);
        let tree = DominatorTree::compute(body, &cfg, &scratch);
        tree.reverse_post_order().iter().any(|&block| {
            body.block_insts(block).iter().any(
                |&inst| matches!(body.inst(inst), InstData::Call { func, .. } if *func == missing),
            )
        })
    })
}

/// A pass list as `--passes` spells it.
fn pass_names(passes: &[Pass]) -> String {
    passes
        .iter()
        .map(|pass| pass.name())
        .collect::<Vec<_>>()
        .join(",")
}

/// The module for `seed`.
pub(super) fn generate_queries(seed: u64) -> String {
    let mut rng = Rng::new(seed);
    let words: Vec<u32> = (0..2)
        .map(|_| u32::try_from(rng.below(256)).expect("a byte fits"))
        .collect();
    let mut body = Body {
        rng,
        text: String::new(),
        values: 2,
        blocks: 1,
        scope: vec![0, 1],
        budget: 14,
        depth: 0,
        variant: false,
    };
    body.text.push_str("block0(v0: i32, v1: i32):\n");
    body.region();
    let result = body.combine();
    let _ = writeln!(body.text, "    return v{result}");
    let mut out = String::new();
    let _ = writeln!(out, "function @putchar(i32) -> i32 external\n");
    let _ = writeln!(out, "function @missing() -> i32 external\n");
    for (index, word) in words.iter().enumerate() {
        let _ = writeln!(
            out,
            "global @in{index} internal size 4, align 4 = bytes \"{:08x}\"",
            word.swap_bytes()
        );
    }
    let _ = write!(
        out,
        "\nfunction @f(i32 noundef, i32 noundef) -> i32 internal {{\n{}}}\n",
        body.text
    );
    // `main` passes constants, which inlining substitutes, and values it
    // loads, which stay unknown.
    let constants = [body.rng.below(9), body.rng.below(9)];
    let _ = write!(
        out,
        "
function @main() -> i32 external {{
block0:
    v0 = global_addr @in0
    v1 = load.i32 v0, align 4
    v2 = global_addr @in1
    v3 = load.i32 v2, align 4
    v4 = iconst.i32 {}
    v5 = iconst.i32 {}
    v6 = call @f(v4, v5)
    v7 = call @f(v1, v5)
    v8 = call @f(v4, v3)
    v9 = call @f(v1, v3)
    v10 = iconst.i32 10
    v11 = call @putchar(v10)
    v12 = xor.i32 v6, v7
    v13 = xor.i32 v8, v9
    v14 = iadd.i32 v12, v13
    v15 = iconst.i32 127
    v16 = and.i32 v14, v15
    return v16
}}
",
        constants[0], constants[1]
    );
    out
}

/// The body of `@f` as it is written: blocks in text, the values in scope at
/// the point being written, and how much more to write.
struct Body {
    rng:     Rng,
    text:    String,
    values:  u32,
    blocks:  u32,
    /// The `i32` values that dominate the point being written.
    scope:   Vec<u32>,
    /// The statements left to write.
    budget:  u32,
    depth:   u32,
    /// Whether to write the second of the equal forms, in the other arms of
    /// a query's branch. It changes the text, never the random draws.
    variant: bool,
}

impl Body {
    /// Writes `text` as the definition of a new value and returns it.
    fn def(&mut self, text: std::fmt::Arguments<'_>) -> u32 {
        let value = self.values;
        self.values += 1;
        let _ = writeln!(self.text, "    v{value} = {text}");
        value
    }

    fn constant(&mut self, constant: u64) -> u32 {
        self.def(format_args!("iconst.i32 {constant}"))
    }

    fn block(&mut self) -> u32 {
        let block = self.blocks;
        self.blocks += 1;
        block
    }

    /// Starts `block`, which has no parameters.
    fn enter(&mut self, block: u32) {
        let _ = writeln!(self.text, "block{block}:");
    }

    /// Starts `block` with `params` new parameters, returned.
    fn start(&mut self, block: u32, params: usize) -> Vec<u32> {
        let params: Vec<u32> = (0..params)
            .map(|_| {
                let value = self.values;
                self.values += 1;
                value
            })
            .collect();
        let list: Vec<String> = params
            .iter()
            .map(|value| format!("v{value}: i32"))
            .collect();
        if list.is_empty() {
            let _ = writeln!(self.text, "block{block}:");
        } else {
            let _ = writeln!(self.text, "block{block}({}):", list.join(", "));
        }
        params
    }

    /// A value in scope.
    fn pick(&mut self) -> u32 {
        let index = self.rng.index(self.scope.len());
        self.scope[index]
    }

    /// Writes statements until the budget or a random stop ends the region.
    fn region(&mut self) {
        while self.budget > 0 && !self.rng.chance(15) {
            self.budget -= 1;
            let deep = self.depth >= 3;
            match self.rng.below(if deep { 3 } else { 10 }) {
                | 0 | 1 => self.arithmetic(),
                | 2 => self.output(),
                | 3 | 4 => self.query_branch(),
                | 5 => self.branch(),
                | 6 => self.counted_loop(),
                | 7 => self.switch(),
                | 8 => self.guard(),
                | _ => self.query_switch(),
            }
        }
    }

    /// A value of an operation on two in scope, in either of two equal forms.
    fn arithmetic(&mut self) {
        let a = self.pick();
        let b = self.pick();
        let op = self.rng.below(6);
        let shift = self.rng.below(8);
        let value = match (op, self.variant) {
            | (0, false) => self.def(format_args!("iadd.i32 v{a}, v{b}")),
            | (0, true) => {
                let zero = self.constant(0);
                let negated = self.def(format_args!("isub.i32 v{zero}, v{b}"));
                self.def(format_args!("isub.i32 v{a}, v{negated}"))
            },
            | (1, _) => self.def(format_args!("isub.i32 v{a}, v{b}")),
            | (2, _) => self.def(format_args!("imul.i32 v{a}, v{b}")),
            | (3, false) => self.def(format_args!("xor.i32 v{a}, v{b}")),
            | (3, true) => {
                let or = self.def(format_args!("or.i32 v{a}, v{b}"));
                let and = self.def(format_args!("and.i32 v{a}, v{b}"));
                self.def(format_args!("isub.i32 v{or}, v{and}"))
            },
            | (4, _) => self.def(format_args!("and.i32 v{a}, v{b}")),
            | _ => {
                let amount = self.constant(shift);
                self.def(format_args!("shl.i32 v{a}, v{amount}"))
            },
        };
        self.scope.push(value);
    }

    /// Prints a character from a value in scope.
    fn output(&mut self) {
        let value = self.pick();
        self.print(value);
    }

    /// Prints a character from `value`.
    fn print(&mut self, value: u32) {
        let mask = self.constant(31);
        let low = self.def(format_args!("and.i32 v{value}, v{mask}"));
        let base = self.constant(48);
        let character = self.def(format_args!("iadd.i32 v{low}, v{base}"));
        _ = self.def(format_args!("call @putchar(v{character})"));
    }

    /// A query of a value in scope, a constant, or a parameter.
    fn query(&mut self) -> u32 {
        let operand = match self.rng.below(4) {
            | 0 => {
                let constant = self.rng.below(9);
                self.constant(constant)
            },
            | 1 => 0,
            | _ => self.pick(),
        };
        self.def(format_args!("is_constant v{operand}"))
    }

    /// A `brif` on a query, whose two arms are the same program.
    fn query_branch(&mut self) {
        let query = self.query();
        self.same_arms(2, |body, targets| {
            let _ = writeln!(
                body.text,
                "    brif v{query}, {}, {}",
                targets[0], targets[1]
            );
        });
    }

    /// A `switch` on a query, whose cases are the same program.
    fn query_switch(&mut self) {
        let query = self.query();
        let value = self.def(format_args!("zext.i32 v{query}"));
        self.same_arms(3, |body, targets| {
            let _ = writeln!(
                body.text,
                "    switch v{value}, {}, [0: {}, 1: {}]",
                targets[0], targets[1], targets[2]
            );
        });
    }

    /// Writes `arms` arms that are one program, entered from the terminator
    /// `branch` writes given the arms' edges, and their join. Where the
    /// program is empty, one arm may compute its values before the branch
    /// and go straight to the join (two such edges of one terminator would
    /// have to pass the same values).
    fn same_arms(&mut self, arms: usize, branch: impl FnOnce(&mut Self, &[String])) {
        let params = 1 + self.rng.index(2);
        let empty = self.rng.chance(40);
        let layout = self.rng.next();
        let join = self.block();
        let scope = self.scope.len();
        let budget = self.budget;
        let start = self.rng.clone();
        // The direct arms' values, computed before the branch.
        let mut targets = Vec::new();
        let mut bodies = Vec::new();
        for arm in 0..arms {
            let direct = empty && layout % 4 == arm as u64;
            let variant = arm % 2 == 1;
            if direct {
                self.rng = start.clone();
                let saved = std::mem::replace(&mut self.variant, variant);
                let args = self.arm_values(params);
                self.variant = saved;
                targets.push(edge(join, &args));
            } else {
                let block = self.block();
                targets.push(format!("block{block}"));
                bodies.push((block, variant));
            }
        }
        branch(self, &targets);
        let mut end = None;
        for (block, variant) in bodies {
            self.rng = start.clone();
            self.budget = budget;
            self.scope.truncate(scope);
            self.enter(block);
            let saved = std::mem::replace(&mut self.variant, variant);
            self.depth += 1;
            if !empty {
                self.region();
            }
            let args = self.arm_values(params);
            self.depth -= 1;
            self.variant = saved;
            let _ = writeln!(self.text, "    jump {}", edge(join, &args));
            end = Some((self.rng.clone(), self.budget));
        }
        if let Some((rng, budget)) = end {
            self.rng = rng;
            self.budget = budget;
        }
        self.scope.truncate(scope);
        let values = self.start(join, params);
        self.scope.extend(values);
    }

    /// The values an arm of a query's branch passes to its join, equal in
    /// every arm: a value in scope, a constant, or a value of two.
    fn arm_values(&mut self, count: usize) -> Vec<u32> {
        (0..count)
            .map(|_| {
                let kind = self.rng.below(3);
                let constant = self.rng.below(4);
                let a = self.pick();
                let b = self.pick();
                match (kind, self.variant) {
                    | (0, _) => a,
                    | (1, false) => self.constant(constant),
                    | (1, true) => {
                        let zero = self.def(format_args!("xor.i32 v{a}, v{a}"));
                        let constant = self.constant(constant);
                        self.def(format_args!("iadd.i32 v{zero}, v{constant}"))
                    },
                    | (_, false) => self.def(format_args!("iadd.i32 v{a}, v{b}")),
                    | (_, true) => self.def(format_args!("iadd.i32 v{b}, v{a}")),
                }
            })
            .collect()
    }

    /// An ordinary `brif`, on values in scope, on the last join's value, or
    /// on a condition `fold` decides, whose arms differ.
    fn branch(&mut self) {
        let a = self.pick();
        let b = self.pick();
        let last = *self.scope.last().expect("the parameters are in scope");
        let condition = match self.rng.below(4) {
            | 0 => self.def(format_args!("icmp.i32 slt v{a}, v{b}")),
            | 1 => {
                let constant = self.rng.below(4);
                let constant = self.constant(constant);
                self.def(format_args!("icmp.i32 ne v{last}, v{constant}"))
            },
            | 2 => {
                let zero = self.constant(0);
                let product = self.def(format_args!("imul.i32 v{a}, v{zero}"));
                self.def(format_args!("icmp.i32 ne v{product}, v{zero}"))
            },
            | _ => {
                let zero = self.constant(0);
                let masked = self.def(format_args!("and.i32 v{a}, v{zero}"));
                self.def(format_args!("icmp.i32 eq v{masked}, v{zero}"))
            },
        };
        let then = self.block();
        let otherwise = self.block();
        let _ = writeln!(
            self.text,
            "    brif v{condition}, block{then}, block{otherwise}"
        );
        self.different_arms(&[then, otherwise]);
    }

    /// An ordinary `switch` on the low bits of a value in scope.
    fn switch(&mut self) {
        let a = self.pick();
        let mask = self.constant(3);
        let value = self.def(format_args!("and.i32 v{a}, v{mask}"));
        let arms = [self.block(), self.block(), self.block()];
        let _ = writeln!(
            self.text,
            "    switch v{value}, block{}, [0: block{}, 2: block{}]",
            arms[0], arms[1], arms[2]
        );
        self.different_arms(&arms);
    }

    /// Writes the independent arms `blocks` and their join, which receives
    /// one value from each.
    fn different_arms(&mut self, blocks: &[u32]) {
        let join = self.block();
        let scope = self.scope.len();
        self.depth += 1;
        for &block in blocks {
            self.scope.truncate(scope);
            self.enter(block);
            self.region();
            let value = self.pick();
            let _ = writeln!(self.text, "    jump {}", edge(join, &[value]));
        }
        self.depth -= 1;
        self.scope.truncate(scope);
        let values = self.start(join, 1);
        self.scope.extend(values);
    }

    /// A loop that runs a body 0 to 3 times (a constant count, or the low
    /// bits of a value in scope), adding a value of each pass to a sum.
    fn counted_loop(&mut self) {
        let start = self.pick();
        let count = if self.rng.chance(50) {
            let constant = self.rng.below(4);
            self.constant(constant)
        } else {
            let a = self.pick();
            let mask = self.constant(3);
            self.def(format_args!("and.i32 v{a}, v{mask}"))
        };
        let zero = self.constant(0);
        let one = self.constant(1);
        let header = self.block();
        let body = self.block();
        let exit = self.block();
        let _ = writeln!(self.text, "    jump block{header}(v{zero}, v{start})");
        let params = self.start(header, 2);
        let (index, sum) = (params[0], params[1]);
        let more = self.def(format_args!("icmp.i32 slt v{index}, v{count}"));
        let _ = writeln!(
            self.text,
            "    brif v{more}, block{body}, block{exit}(v{sum})"
        );
        let scope = self.scope.len();
        self.enter(body);
        self.scope.extend([index, sum]);
        self.depth += 1;
        self.region();
        self.depth -= 1;
        let value = self.pick();
        let next_sum = self.def(format_args!("iadd.i32 v{sum}, v{value}"));
        let next = self.def(format_args!("iadd.i32 v{index}, v{one}"));
        let _ = writeln!(self.text, "    jump block{header}(v{next}, v{next_sum})");
        self.scope.truncate(scope);
        let result = self.start(exit, 1);
        self.scope.extend(result);
    }

    /// A call of the undefined `@missing` behind a branch on whether a join
    /// differs from a constant, which it never does: every edge into it
    /// passes the constant, or the value of a join of the same kind, down
    /// to a join of the two arms of a query of a volatile load. Only
    /// closing can answer that query, so closing must decide the joins and
    /// remove the call, however many joins the chain has.
    fn guard(&mut self) {
        let levels = self.rng.below(3);
        let constant = self.rng.below(4);
        let literal = self.constant(constant);
        let value = self.guard_join(levels, literal);
        let differs = self.def(format_args!("icmp.i32 ne v{value}, v{literal}"));
        let missing = self.block();
        let after = self.block();
        let _ = writeln!(
            self.text,
            "    brif v{differs}, block{missing}, block{after}"
        );
        self.enter(missing);
        _ = self.def(format_args!("call @missing()"));
        let _ = writeln!(self.text, "    jump block{after}");
        self.enter(after);
        self.scope.push(value);
    }

    /// Writes a join of the guard chain `level` joins above the query and
    /// returns its parameter, which is `literal`.
    fn guard_join(&mut self, level: u64, literal: u32) -> u32 {
        let (then, otherwise, join) = (self.block(), self.block(), self.block());
        let condition = if level == 0 {
            let address = self.def(format_args!("global_addr @in0"));
            let loaded = self.def(format_args!("load.i32 volatile v{address}, align 4"));
            self.def(format_args!("is_constant v{loaded}"))
        } else {
            let a = self.pick();
            let b = self.pick();
            self.def(format_args!("icmp.i32 slt v{a}, v{b}"))
        };
        let _ = writeln!(
            self.text,
            "    brif v{condition}, block{then}, block{otherwise}"
        );
        // The arms print the same, so that no pass merges them.
        let printed = self.pick();
        self.enter(then);
        let passed = if level == 0 {
            self.print(printed);
            literal
        } else {
            self.guard_join(level - 1, literal)
        };
        let _ = writeln!(self.text, "    jump {}", edge(join, &[passed]));
        self.enter(otherwise);
        self.print(printed);
        let _ = writeln!(self.text, "    jump {}", edge(join, &[literal]));
        self.start(join, 1)[0]
    }

    /// The function's result: the last few values in scope combined.
    fn combine(&mut self) -> u32 {
        let mut result = self.pick();
        for offset in 1..4.min(self.scope.len()) {
            let value = self.scope[self.scope.len() - offset];
            result = self.def(format_args!("xor.i32 v{result}, v{value}"));
        }
        result
    }
}

/// An edge to `block` passing `args`.
fn edge(block: u32, args: &[u32]) -> String {
    if args.is_empty() {
        return format!("block{block}");
    }
    let args: Vec<String> = args.iter().map(|value| format!("v{value}")).collect();
    format!("block{block}({})", args.join(", "))
}
