//! Which optional or enum is known to hold no reference where a block starts: `none`, or a
//! variant with none in it, on the way a branch took on finding that out. Its loans end there,
//! though it's still dropped later: after `f(&mut x) else return`, nothing keeps `x` lent on
//! the way out.

use som_mir::*;
use std::collections::BTreeSet;

/// By block: the local that holds no reference from its start, whatever its type could hold.
pub(crate) fn without_refs(mir: &Mir, body: &Body, has_ref: impl Fn(TypeId) -> bool) -> Vec<Option<Local>> {
    let mut before: Vec<Vec<usize>> = vec![Vec::new(); body.blocks.len()];
    // The function starts at the first, which is a way there too.
    before[0].push(usize::MAX);
    for (b, block) in body.blocks.iter().enumerate() {
        for next in block.terminator.kind.successors() {
            before[next.index()].push(b);
        }
    }
    (0..body.blocks.len())
        .map(|b| {
            let &[from] = &before[b][..] else { return None };
            if from == usize::MAX { return None; }
            let (local, _) = tested(body, from, b)?;
            let ty = body.local(local).ty;
            let refless = match mir.types.get(ty) {
                Ty::Optional(_) => possible(body, &before, b, local, 2) == BTreeSet::from([0]),
                Ty::Struct(def, args) => {
                    let def = mir.struct_def(*def, args);
                    let count = def.variants.as_ref()?.len();
                    possible(body, &before, b, local, count)
                        .into_iter()
                        .all(|v| !def.variant_fields(v).iter().any(|&f| has_ref(def.fields[f].1)))
                }
                _ => false,
            };
            refless.then_some(local)
        })
        .collect()
}

/// Which of its `count` variants `local` may be at the start of block `b`, going by the
/// branches every way there took since it was written. An optional's are 0, `none`, and 1.
fn possible(body: &Body, before: &[Vec<usize>], b: usize, local: Local, count: usize) -> BTreeSet<usize> {
    let mut left: BTreeSet<usize> = (0..count).collect();
    let mut at = b;
    let mut seen = BTreeSet::from([b]);
    while let &[from] = &before[at][..]
        && from != usize::MAX
    {
        if let Some((tested, is)) = tested(body, from, at)
            && tested == local
        {
            left.retain(|&v| match is {
                Is::Variant(only) => v == only,
                Is::Not(other) => v != other,
            });
        }
        if body.blocks[Id::new(from)].stmts.iter().any(|stmt| writes(stmt, local)) || !seen.insert(from) {
            break;
        }
        at = from;
    }
    left
}

enum Is {
    Variant(usize),
    Not(usize),
}

/// What going from block `from` to `to` says of the local whose variant `from` branches on.
fn tested(body: &Body, from: usize, to: usize) -> Option<(Local, Is)> {
    let block = &body.blocks[Id::new(from)];
    let TerminatorKind::Branch { condition, then, otherwise } = &block.terminator.kind else { return None };
    if then == otherwise {
        return None;
    }
    let (local, variant, since) = match condition {
        Operand::Copy(place) | Operand::Move(place) if place.projection.is_empty() => {
            let (s, rvalue) = block.stmts.iter().enumerate().rev().find_map(|(s, stmt)| match &stmt.kind {
                StatementKind::Assign(to, rvalue) if to == place => Some((s, rvalue)),
                _ => None,
            })?;
            match rvalue {
                Rvalue::Use(op) => (tag(op)?, 1, s),
                Rvalue::Binary { op: BinOp::Equals, lhs, rhs: Operand::Const(Const { kind: ConstKind::Int(v), .. }) } => {
                    (tag(lhs)?, usize::try_from(*v).ok()?, s)
                }
                _ => return None,
            }
        }
        op => (tag(op)?, 1, block.stmts.len()),
    };
    // Written again since it was looked at: what was found isn't of what it is now.
    if block.stmts.iter().skip(since).any(|stmt| writes(stmt, local)) {
        return None;
    }
    let is = if then.index() == to { Is::Variant(variant) } else { Is::Not(variant) };
    Some((local, is))
}

/// The local `op` reads the tag of, an optional's or an enum's.
fn tag(op: &Operand) -> Option<Local> {
    match op {
        Operand::Copy(place) | Operand::Move(place) if place.projection == [Projection::Field(0)] => Some(place.local),
        _ => None,
    }
}

/// Whether `stmt` may change which variant `local` is: writes it, or lends it to be written.
fn writes(stmt: &Statement, local: Local) -> bool {
    match &stmt.kind {
        StatementKind::Assign(_, Rvalue::Ref { mutable: true, place }) if place.local == local => true,
        StatementKind::Assign(place, _) => place.local == local,
        _ => false,
    }
}
