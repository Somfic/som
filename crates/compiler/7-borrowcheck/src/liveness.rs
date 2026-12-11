//! Which locals may still be read: one that won't be is done with its loans. `let r = &x`
//! lends `x` only up to the last read of `r`; a call's receiver, lent before its arguments are
//! worked out, is never read on the path where an argument leaves early (`?`, `else return`),
//! and mustn't keep what it borrows past there.

use som_mir::*;
use std::collections::BTreeSet;

pub(crate) struct Liveness {
    /// By block: the locals that may be read from its start.
    pub(crate) live_in: Vec<BTreeSet<Local>>,
    /// By block: the locals that may be read after it.
    live_out: Vec<BTreeSet<Local>>,
}

impl Liveness {
    pub(crate) fn new(body: &Body, tracked: impl Fn(Local) -> bool) -> Liveness {
        let n = body.blocks.len();
        let mut live_in: Vec<BTreeSet<Local>> = vec![BTreeSet::new(); n];
        let mut live_out: Vec<BTreeSet<Local>> = vec![BTreeSet::new(); n];
        let mut changed = true;
        while changed {
            changed = false;
            for b in (0..n).rev() {
                let block = &body.blocks[Id::new(b)];
                let mut out = BTreeSet::new();
                for next in block.terminator.kind.successors() {
                    out.extend(live_in[next.index()].iter().copied());
                }
                let mut live = out.clone();
                terminator(&block.terminator.kind, &mut live);
                for stmt in block.stmts.iter().rev() {
                    statement(&stmt.kind, &mut live);
                }
                live.retain(|&l| tracked(l));
                out.retain(|&l| tracked(l));
                if live != live_in[b] || out != live_out[b] {
                    live_in[b] = live;
                    live_out[b] = out;
                    changed = true;
                }
            }
        }
        Liveness { live_in, live_out }
    }

    /// By statement of block `b`: the locals that may be read after it.
    pub(crate) fn after_each(&self, body: &Body, b: usize) -> Vec<BTreeSet<Local>> {
        let block = &body.blocks[Id::new(b)];
        let mut live = self.live_out[b].clone();
        terminator(&block.terminator.kind, &mut live);
        let mut after = vec![BTreeSet::new(); block.stmts.len()];
        for (s, stmt) in block.stmts.iter().enumerate().rev() {
            after[s] = live.clone();
            statement(&stmt.kind, &mut live);
        }
        after
    }
}

/// `live` before `kind`, given it after.
fn statement(kind: &StatementKind, live: &mut BTreeSet<Local>) {
    match kind {
        StatementKind::Assign(place, rvalue) => {
            if place.projection.is_empty() {
                live.remove(&place.local);
            } else {
                read_place(place, live);
            }
            for op in rvalue.operands() {
                read(op, live);
            }
            if let Rvalue::Ref { place, .. } = rvalue {
                read_place(place, live);
            }
        }
        StatementKind::Drop { place, flag, .. } => {
            read_place(place, live);
            live.extend(*flag);
        }
        StatementKind::StorageLive(_) | StatementKind::StorageDead(_) => {}
    }
}

fn terminator(kind: &TerminatorKind, live: &mut BTreeSet<Local>) {
    if let TerminatorKind::Branch { condition, .. } = kind {
        read(condition, live);
    }
}

fn read(op: &Operand, live: &mut BTreeSet<Local>) {
    if let Operand::Copy(place) | Operand::Move(place) = op {
        read_place(place, live);
    }
}

fn read_place(place: &Place, live: &mut BTreeSet<Local>) {
    live.insert(place.local);
    for projection in &place.projection {
        if let Projection::Index(index) = projection {
            live.insert(*index);
        }
    }
}
