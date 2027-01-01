//! Whether every `shader::barrier()` in a kernel is reached by every thread of its group, as
//! WGSL requires and naga doesn't check: a barrier some threads skip waits for them forever,
//! or does whatever the GPU happens to do.
//!
//! What can differ between a group's threads, *varies*: the item's index (and the item as it
//! is, for a kernel that updates it), `shader::lane()`, what an `Atomic` or `Shared` memory gives,
//! a buffer's item at an index that varies, and whatever is worked out from those or set where
//! only some threads go. A block runs for only some threads when a branch whose condition
//! varies leads to it, before the paths join again (the branch's post-dominators). A barrier
//! there, or a call to a function that waits at one, is an error. A function is followed with
//! its parameters varying as what it's given does.

use som_base::reason;
use som_base::message::code;
use som_base::msg;
use som_mir::builtins::{Gpu, GpuValue, ImageRead};
use som_mir::*;
use std::collections::{HashMap, HashSet};

use crate::error::Problem;

/// Checks the barriers kernel `entry` waits at, its parameters varying but a `&` to its
/// uniforms.
pub(crate) fn check(mir: &Mir, entry: FuncId) -> Result<(), Problem> {
    let mut check = Check {
        mir,
        waits: HashMap::new(),
        varying: HashMap::new(),
        seen: HashSet::new(),
    };
    if !check.waits(entry, &mut HashSet::new()) {
        return Ok(());
    }
    let func = &mir.funcs[entry];
    let params = func
        .params
        .iter()
        .map(|&p| !matches!(mir.types.get(p), Ty::Ref { .. }))
        .collect();
    check.function(entry, params)
}

struct Check<'a> {
    mir: &'a Mir,
    /// Whether each function waits at a barrier, itself or in what it calls.
    waits: HashMap<FuncId, bool>,
    /// Whether each function gives what varies whatever it's given: reads `lane()`, an
    /// `Atomic` or `Shared` memory, itself or in what it calls.
    varying: HashMap<FuncId, bool>,
    /// Each function checked, with which of its parameters vary.
    seen: HashSet<(FuncId, Vec<bool>)>,
}

/// Whether what `gpu` gives varies whatever it's given.
fn always_varies(gpu: Gpu) -> bool {
    match gpu {
        Gpu::Value(GpuValue::Lane) | Gpu::Atomic(_) | Gpu::SharedItem => true,
        Gpu::Value(GpuValue::Group | GpuValue::Pixel | GpuValue::Instance)
        | Gpu::Variant
        | Gpu::Barrier
        | Gpu::Discard
        | Gpu::Item
        | Gpu::ItemClamped
        | Gpu::ItemLent
        | Gpu::SetItem
        | Gpu::Image(_)
        | Gpu::Shared
        | Gpu::SetSharedItem
        | Gpu::Ray(_) => false,
    }
}

/// A buffer's or image's item, which varies where its index does.
fn is_item_read(gpu: Gpu) -> bool {
    matches!(gpu, Gpu::Item | Gpu::ItemLent | Gpu::Image(ImageRead::Get))
}

impl Check<'_> {
    fn is_barrier(&self, func: FuncId) -> bool {
        self.mir.funcs[func].gpu() == Some(Gpu::Barrier)
    }

    fn calls(&self, func: FuncId) -> Vec<FuncId> {
        let Some(body) = &self.mir.funcs[func].body else {
            return Vec::new();
        };
        (body.blocks.iter())
            .flat_map(|b| &b.stmts)
            .filter_map(|s| match &s.kind {
                StatementKind::Assign(_, Rvalue::Call { func, .. }) => Some(*func),
                _ => None,
            })
            .collect()
    }

    fn waits(&mut self, func: FuncId, open: &mut HashSet<FuncId>) -> bool {
        if let Some(&known) = self.waits.get(&func) {
            return known;
        }
        if !open.insert(func) {
            return false;
        }
        let waits = self
            .calls(func)
            .into_iter()
            .any(|callee| self.is_barrier(callee) || self.waits(callee, open));
        self.waits.insert(func, waits);
        waits
    }

    fn varying(&mut self, func: FuncId, open: &mut HashSet<FuncId>) -> bool {
        if let Some(&known) = self.varying.get(&func) {
            return known;
        }
        if self.mir.funcs[func].gpu().is_some_and(always_varies) {
            return true;
        }
        if !open.insert(func) {
            return false;
        }
        let varies = (self.calls(func).into_iter()).any(|callee| self.varying(callee, open));
        self.varying.insert(func, varies);
        varies
    }

    /// Checks `func`, `params` saying which of its parameters vary.
    fn function(&mut self, func: FuncId, params: Vec<bool>) -> Result<(), Problem> {
        if !self.seen.insert((func, params.clone())) {
            return Ok(());
        }
        let Some(body) = &self.mir.funcs[func].body else {
            return Ok(());
        };
        let mut varies: HashSet<Local> = (params.iter().enumerate())
            .filter(|(_, v)| **v)
            .map(|(i, _)| Local::new(i + 1))
            .collect();
        let after = post_dominators(body);
        // What varies, and where only some threads go, until neither grows.
        let mut some_only: HashSet<BlockId> = HashSet::new();
        loop {
            let before = (varies.len(), some_only.len());
            for (id, block) in body.blocks.iter_with_ids() {
                if let TerminatorKind::Branch { condition, .. } = &block.terminator.kind
                    && operand_varies(condition, &varies)
                {
                    some_only.extend(controlled(body, id, &after));
                }
                for statement in &block.stmts {
                    let StatementKind::Assign(place, rvalue) = &statement.kind else {
                        continue;
                    };
                    if some_only.contains(&id) || self.rvalue_varies(rvalue, &varies) {
                        varies.insert(place.local);
                    }
                }
            }
            if (varies.len(), some_only.len()) == before {
                break;
            }
        }
        for (id, block) in body.blocks.iter_with_ids() {
            for statement in &block.stmts {
                let StatementKind::Assign(_, Rvalue::Call { func: callee, args }) = &statement.kind
                else {
                    continue;
                };
                let name = self.mir.funcs[*callee].name.clone();
                let barrier = self.is_barrier(*callee);
                if !barrier && !self.waits(*callee, &mut HashSet::new()) {
                    continue;
                }
                if some_only.contains(&id) {
                    let what = match barrier {
                        true => code("shader::barrier()"),
                        false => code(format!("{}(…)", crate::short_fn(&name))),
                    };
                    return Err(Problem {
                        message: msg![what.clone(), " is reached by only some threads of a group"],
                        span: statement.span.clone(),
                        label: match barrier {
                            true => "here, where only some go".into(),
                            false => msg!["here, where only some go: it waits at a barrier"],
                        },
                        notes: reason(msg![
                            "a barrier has to be reached by every thread of the group, the same number of times: \
                             not in an ",
                            code("if"),
                            ", a loop or after a ",
                            code("return"),
                            " that depends on the item's index, ",
                            code("shader::lane()"),
                            ", or what's read at them"
                        ]),
                    });
                }
                if !barrier {
                    let given = args.iter().map(|a| operand_varies(a, &varies)).collect();
                    self.function(*callee, given)?;
                }
            }
        }
        Ok(())
    }

    fn rvalue_varies(&mut self, rvalue: &Rvalue, varies: &HashSet<Local>) -> bool {
        if let Rvalue::Call { func, args } = rvalue {
            if self.mir.funcs[*func].gpu().is_some_and(is_item_read) {
                return args.iter().skip(1).any(|a| operand_varies(a, varies));
            }
            return self.varying(*func, &mut HashSet::new())
                || args.iter().any(|a| operand_varies(a, varies));
        }
        rvalue
            .operands()
            .into_iter()
            .any(|op| operand_varies(op, varies))
            || matches!(rvalue, Rvalue::Ref { place, .. } if place_varies(place, varies))
    }
}

fn place_varies(place: &Place, varies: &HashSet<Local>) -> bool {
    place.locals().any(|l| varies.contains(&l))
}

fn operand_varies(op: &Operand, varies: &HashSet<Local>) -> bool {
    match op {
        Operand::Copy(place) | Operand::Move(place) => place_varies(place, varies),
        Operand::Const(_) => false,
    }
}

/// Each block's post-dominators: the blocks every way from it to the end goes through.
fn post_dominators(body: &Body) -> HashMap<BlockId, HashSet<BlockId>> {
    let ids: Vec<BlockId> = body.blocks.iter_with_ids().map(|(id, _)| id).collect();
    let all: HashSet<BlockId> = ids.iter().copied().collect();
    let mut after: HashMap<BlockId, HashSet<BlockId>> =
        ids.iter().map(|&id| (id, all.clone())).collect();
    loop {
        let mut changed = false;
        for &id in ids.iter().rev() {
            let successors = body.blocks[id].terminator.kind.successors();
            let mut common: Option<HashSet<BlockId>> = None;
            for s in successors {
                let theirs = &after[&s];
                common = Some(match common {
                    Some(c) => c.intersection(theirs).copied().collect(),
                    None => theirs.clone(),
                });
            }
            let mut mine = common.unwrap_or_default();
            mine.insert(id);
            if mine != after[&id] {
                after.insert(id, mine);
                changed = true;
            }
        }
        if !changed {
            return after;
        }
    }
}

/// The blocks branch `at` decides whether to run: reached from it before the paths join.
fn controlled(
    body: &Body,
    at: BlockId,
    after: &HashMap<BlockId, HashSet<BlockId>>,
) -> HashSet<BlockId> {
    let join = &after[&at];
    let mut found = HashSet::new();
    let mut stack = body.blocks[at].terminator.kind.successors();
    while let Some(b) = stack.pop() {
        if join.contains(&b) || !found.insert(b) {
            continue;
        }
        stack.extend(body.blocks[b].terminator.kind.successors());
    }
    found
}
