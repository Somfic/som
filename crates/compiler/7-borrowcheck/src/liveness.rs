//! Which temporaries may still be read: one that won't be is done with its loans. A call's
//! receiver, lent before its arguments are worked out, is never read on the path where an
//! argument leaves early (`?`, `else return`), and mustn't keep what it borrows past there.

use som_mir::*;
use std::collections::BTreeSet;

pub(crate) struct Liveness {
    /// By block: the temporaries that may be read after it.
    live_out: Vec<BTreeSet<Local>>,
}

impl Liveness {
    pub(crate) fn new(body: &Body, is_temp: impl Fn(Local) -> bool) -> Liveness {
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
                live.retain(|&l| is_temp(l));
                out.retain(|&l| is_temp(l));
                if live != live_in[b] || out != live_out[b] {
                    live_in[b] = live;
                    live_out[b] = out;
                    changed = true;
                }
            }
        }
        Liveness { live_out }
    }

    /// The temporaries that may be read after statement `s` of block `b`.
    pub(crate) fn after(&self, body: &Body, b: usize, s: usize) -> BTreeSet<Local> {
        let block = &body.blocks[Id::new(b)];
        let mut live = self.live_out[b].clone();
        terminator(&block.terminator.kind, &mut live);
        for stmt in block.stmts[s + 1..].iter().rev() {
            statement(&stmt.kind, &mut live);
        }
        live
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
