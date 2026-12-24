//! Constant folding: works out at compile time what doesn't depend on the program's input.
//!
//! Each function's body is simplified until nothing changes:
//!
//! - `1 + 2` becomes `3`, `!true` becomes `false`.
//! - A local assigned a constant exactly once, and never borrowed, is replaced by that
//!   constant wherever it's read. The borrow checker has already made sure nothing reads
//!   a local before it's assigned, so every read sees that one value.
//! - A branch on a constant becomes a `goto`, and blocks nothing can reach any more are
//!   removed.
//!
//! The assignments left behind to locals nothing reads any more are removed by
//! [`dce`](crate::dce).
//!
//! A folded value has to be exactly what the program would have computed at run time.
//! Integers wrap to their type's width (the C backend compiles with `-fwrapv` for
//! this). Anything that traps (dividing by zero, `MIN / -1`) or depends on the target
//! (`isize` and `usize` past 32 bits) is left for run time.

use som_mir::*;
use std::collections::HashSet;

pub fn fold(mir: &mut Mir) {
    let types = &mir.types;
    som_base::parallel::each_mut((&mut mir.funcs).into_iter().filter_map(|func| func.body.as_mut()), |body| fold_body(types, body));
}

fn fold_body(types: &TypeTable, body: &mut Body) {
    loop {
        let mut changed = fold_rvalues(types, body);
        changed |= propagate(body);
        changed |= fold_branches(body);
        changed |= remove_unreachable(body);
        changed |= merge_straight_lines(body);
        if !changed {
            break;
        }
    }
}

fn fold_rvalues(types: &TypeTable, body: &mut Body) -> bool {
    let mut changed = false;
    for block in body.blocks.iter_mut() {
        for stmt in &mut block.stmts {
            let StatementKind::Assign(_, rvalue) = &mut stmt.kind else {
                continue;
            };
            let folded = match rvalue {
                Rvalue::Binary {
                    op,
                    lhs: Operand::Const(lhs),
                    rhs: Operand::Const(rhs),
                } => binary(types, *op, lhs, rhs),
                // Known not to go past an end: the check goes, and the branch to failing.
                Rvalue::Overflows {
                    op,
                    lhs: Operand::Const(lhs),
                    rhs: Operand::Const(rhs),
                } => binary(types, op.plain(), lhs, rhs).map(|_| Const {
                    kind: ConstKind::Bool(false),
                    ty: types.bool,
                }),
                Rvalue::Not(Operand::Const(Const {
                    kind: ConstKind::Bool(b),
                    ty,
                })) => Some(Const {
                    kind: ConstKind::Bool(!*b),
                    ty: *ty,
                }),
                // `~n`: every bit flipped, which is `-n - 1`, at the type's width.
                Rvalue::Not(Operand::Const(Const {
                    kind: ConstKind::Int(n),
                    ty,
                })) => match types.get(*ty) {
                    Ty::Int(int) => wrap(!*n, *int).map(|n| Const {
                        kind: ConstKind::Int(n),
                        ty: *ty,
                    }),
                    _ => None,
                },
                _ => None,
            };
            if let Some(c) = folded {
                *rvalue = Rvalue::Use(Operand::Const(c));
                changed = true;
            }
        }
    }
    changed
}

/// `lhs op rhs`, or `None` if it can't be worked out now. Both operands have the same
/// type; the type checker made sure of that.
fn binary(types: &TypeTable, op: BinOp, lhs: &Const, rhs: &Const) -> Option<Const> {
    let ty = lhs.ty;
    let arithmetic = |kind| Some(Const { kind, ty });
    let compare = |b| {
        Some(Const {
            kind: ConstKind::Bool(b),
            ty: types.bool,
        })
    };
    match (&lhs.kind, &rhs.kind, types.get(ty)) {
        // A shift's amount can be of another type: it's taken as the number it is.
        (ConstKind::Int(a), ConstKind::Int(b), Ty::Int(int))
            if matches!(op, BinOp::ShiftLeft | BinOp::ShiftRight) =>
        {
            let a = value(*a, *int)?;
            arithmetic(ConstKind::Int(shift(op, a, *b, *int)?))
        }
        (ConstKind::Int(a), ConstKind::Int(b), Ty::Int(int)) => {
            let (a, b) = (value(*a, *int)?, value(*b, *int)?);
            match op {
                BinOp::BitAnd => arithmetic(ConstKind::Int(wrap(a & b, *int)?)),
                BinOp::BitOr => arithmetic(ConstKind::Int(wrap(a | b, *int)?)),
                BinOp::BitXor => arithmetic(ConstKind::Int(wrap(a ^ b, *int)?)),
                BinOp::ShiftLeft | BinOp::ShiftRight => unreachable!("folded above"),
                BinOp::Add
                | BinOp::Subtract
                | BinOp::Multiply
                | BinOp::AddWrapping
                | BinOp::SubtractWrapping
                | BinOp::MultiplyWrapping
                | BinOp::AddSaturating
                | BinOp::SubtractSaturating
                | BinOp::MultiplySaturating => {
                    arithmetic(ConstKind::Int(overflowing(op, a, b, *int)?))
                }
                // Dividing by zero, and `MIN / -1`, trap at run time.
                BinOp::Divide | BinOp::Modulo if b == 0 || traps(a, b, *int) => None,
                // Both truncate towards zero.
                BinOp::Divide => arithmetic(ConstKind::Int(wrap(a / b, *int)?)),
                BinOp::Modulo => arithmetic(ConstKind::Int(wrap(a % b, *int)?)),
                BinOp::LessThan => compare(a < b),
                BinOp::GreaterThan => compare(a > b),
                BinOp::LessThanOrEqual => compare(a <= b),
                BinOp::GreaterThanOrEqual => compare(a >= b),
                BinOp::Equals => compare(a == b),
                BinOp::NotEquals => compare(a != b),
                BinOp::And | BinOp::Or => None,
            }
        }
        (ConstKind::Float(_), ConstKind::Float(_), _) if op.integers_only() => None,
        (ConstKind::Float(a), ConstKind::Float(b), Ty::Float(float)) => {
            let (a, b) = (*a, *b);
            let result = |x: f64| {
                // `f32` arithmetic rounds to `f32` at every step.
                let x = match float {
                    FloatTy::F32 => (x as f32) as f64,
                    FloatTy::F64 => x,
                };
                // The C backend can't write infinity or NaN as a literal.
                x.is_finite().then(|| Const {
                    kind: ConstKind::Float(x),
                    ty,
                })
            };
            match (op, float) {
                (BinOp::Add, FloatTy::F32) => result((a as f32 + b as f32) as f64),
                (BinOp::Subtract, FloatTy::F32) => result((a as f32 - b as f32) as f64),
                (BinOp::Multiply, FloatTy::F32) => result((a as f32 * b as f32) as f64),
                (BinOp::Divide, FloatTy::F32) => result((a as f32 / b as f32) as f64),
                (BinOp::Modulo, FloatTy::F32) => result((a as f32 % b as f32) as f64),
                (BinOp::Add, _) => result(a + b),
                (BinOp::Subtract, _) => result(a - b),
                (BinOp::Multiply, _) => result(a * b),
                (BinOp::Divide, _) => result(a / b),
                (BinOp::Modulo, _) => result(a % b),
                (BinOp::LessThan, _) => compare(a < b),
                (BinOp::GreaterThan, _) => compare(a > b),
                (BinOp::LessThanOrEqual, _) => compare(a <= b),
                (BinOp::GreaterThanOrEqual, _) => compare(a >= b),
                (BinOp::Equals, _) => compare(a == b),
                (BinOp::NotEquals, _) => compare(a != b),
                // The type checker only lets integers have bits.
                (
                    BinOp::And
                    | BinOp::Or
                    | BinOp::BitAnd
                    | BinOp::BitOr
                    | BinOp::BitXor
                    | BinOp::ShiftLeft
                    | BinOp::ShiftRight
                    | BinOp::AddWrapping
                    | BinOp::SubtractWrapping
                    | BinOp::MultiplyWrapping
                    | BinOp::AddSaturating
                    | BinOp::SubtractSaturating
                    | BinOp::MultiplySaturating,
                    _,
                ) => None,
            }
        }
        (ConstKind::Bool(a), ConstKind::Bool(b), _) => match op {
            BinOp::And => compare(*a && *b),
            BinOp::Or => compare(*a || *b),
            BinOp::Equals => compare(a == b),
            BinOp::NotEquals => compare(a != b),
            _ => None,
        },
        _ => None,
    }
}

/// `a << n` or `a >> n` of type `int`: moved its width or more, or a negative amount, none of
/// `a`'s bits are left, so `0`, or for `>>` of a negative `a`, `-1`. `None` where the width
/// depends on the target and matters.
fn shift(op: BinOp, a: i128, n: i128, int: IntTy) -> Option<i128> {
    let bits: i128 = match int {
        // At least 32 bits: below that, the same everywhere.
        IntTy::ISize | IntTy::USize if (0..32).contains(&n) => 32,
        IntTy::ISize | IntTy::USize | IntTy::I128 | IntTy::U128 => return None,
        _ => int.bits().into(),
    };
    if !(0..bits).contains(&n) {
        return Some(if op == BinOp::ShiftRight && a < 0 {
            -1
        } else {
            0
        });
    }
    let moved = match op {
        // Through `u128`, so bits moved past the top are dropped, not an overflow.
        BinOp::ShiftLeft => ((a as u128) << n) as i128,
        // `a` is the number it is: `>>` of a negative one keeps it negative.
        _ => a >> n,
    };
    wrap(moved, int)
}

/// The value of the literal `n` as an `int`: `-1` as a `u8` is 255.
fn value(n: i128, int: IntTy) -> Option<i128> {
    wrap(n, int)
}

/// `a + b`, `a - b` or `a * b` of type `int`, as `op` says past either end: `None` where a plain
/// one goes past, which stops the program as it runs, and where the answer depends on the
/// target's pointer width.
fn overflowing(op: BinOp, a: i128, b: i128, int: IntTy) -> Option<i128> {
    let exact = match op.plain() {
        BinOp::Add => a.checked_add(b)?,
        BinOp::Subtract => a.checked_sub(b)?,
        _ => a.checked_mul(b)?,
    };
    // `usize` is 32 bits on some targets: what's past that isn't the same everywhere.
    let (min, max) = match int {
        IntTy::USize => (0, u32::MAX as i128),
        IntTy::ISize => (i32::MIN as i128, i32::MAX as i128),
        IntTy::I128 | IntTy::U128 => return None,
        _ => (int.min(), int.max() as i128),
    };
    if (min..=max).contains(&exact) {
        return Some(exact);
    }
    match op.overflow()? {
        Overflow::Stop => None,
        Overflow::Wrap => wrap(exact, int),
        Overflow::Saturate if int.is_pointer_sized() => None,
        Overflow::Saturate => Some(exact.clamp(min, max)),
    }
}

/// Whether `a / b` is `MIN / -1` in a signed type, which traps on most CPUs. C widens
/// `i8` and `i16` first, so they don't there, but other backends may not.
fn traps(a: i128, b: i128, int: IntTy) -> bool {
    let min = match int {
        IntTy::ISize => i32::MIN.into(),
        IntTy::I128 => return false,
        _ if int.is_signed() => int.min(),
        _ => return false,
    };
    a == min && b == -1
}

/// `n` as a value of type `int`, wrapped to its width; `None` for the 128-bit types, which
/// are left to C, and anything the narrowest pointer width can't hold.
fn wrap(n: i128, int: IntTy) -> Option<i128> {
    match int {
        // Their width depends on the target: only fold what fits in the narrowest.
        IntTy::ISize => i32::try_from(n).ok().map(i128::from),
        IntTy::USize => u32::try_from(n).ok().map(i128::from),
        IntTy::I128 | IntTy::U128 => None,
        _ => Some(int.wrap(n)),
    }
}

/// Replaces reads of locals that only ever hold one constant with that constant.
fn propagate(body: &mut Body) -> bool {
    let mut assigned: Vec<Vec<&Rvalue>> = vec![Vec::new(); body.locals.slots()];
    let mut pinned: HashSet<Local> = body.args().chain([RETURN]).collect();
    pinned.extend(body.outs.iter().copied());
    pinned.extend(crate::dce::dropped_locals(body));
    for stmt in body.blocks.iter().flat_map(|b| &b.stmts) {
        let StatementKind::Assign(dest, rvalue) = &stmt.kind else {
            continue;
        };
        if dest.projection.is_empty() {
            assigned[dest.local.index()].push(rvalue);
        } else {
            pinned.insert(dest.local);
        }
        if let Rvalue::Ref { place, .. } = rvalue {
            pinned.insert(place.local);
        }
    }
    let constants: Vec<Option<Const>> = assigned
        .iter()
        .enumerate()
        .map(|(i, rvalues)| match rvalues.as_slice() {
            [Rvalue::Use(Operand::Const(c))]
                if !pinned.contains(&Id::new(i))
                    && matches!(
                        c.kind,
                        ConstKind::Int(_) | ConstKind::Float(_) | ConstKind::Bool(_)
                    ) =>
            {
                Some(c.clone())
            }
            _ => None,
        })
        .collect();

    let mut changed = false;
    let mut replace = |op: &mut Operand| {
        if let Operand::Copy(place) | Operand::Move(place) = op
            && place.projection.is_empty()
            && let Some(c) = &constants[place.local.index()]
        {
            *op = Operand::Const(c.clone());
            changed = true;
        }
    };
    for block in body.blocks.iter_mut() {
        for stmt in &mut block.stmts {
            if let StatementKind::Assign(_, rvalue) = &mut stmt.kind {
                rvalue.operands_mut().into_iter().for_each(&mut replace);
            }
        }
        if let TerminatorKind::Branch { condition, .. } = &mut block.terminator.kind {
            replace(condition);
        }
    }
    changed
}

fn fold_branches(body: &mut Body) -> bool {
    let mut changed = false;
    for block in body.blocks.iter_mut() {
        if let TerminatorKind::Branch {
            condition:
                Operand::Const(Const {
                    kind: ConstKind::Bool(b),
                    ..
                }),
            then,
            otherwise,
        } = block.terminator.kind
        {
            block.terminator.kind = TerminatorKind::Goto(if b { then } else { otherwise });
            changed = true;
        }
    }
    changed
}

/// Puts a block that's only gone to from one other, by a `Goto`, at the end of that one: what
/// a check worked out to always pass leaves behind.
fn merge_straight_lines(body: &mut Body) -> bool {
    let entry = Id::new(0);
    let mut into = std::collections::HashMap::new();
    for block in body.blocks.iter() {
        for next in block.terminator.kind.successors() {
            *into.entry(next).or_insert(0) += 1;
        }
    }
    let mut changed = false;
    let ids: Vec<BlockId> = body.blocks.iter_with_ids().map(|(id, _)| id).collect();
    for id in ids {
        let Some(TerminatorKind::Goto(next)) = body.blocks.get(id).map(|b| &b.terminator.kind) else {
            continue;
        };
        let next = *next;
        if next == id || next == entry || into.get(&next) != Some(&1) {
            continue;
        }
        let Some(merged) = body.blocks.remove(next) else {
            continue;
        };
        let block = &mut body.blocks[id];
        block.stmts.extend(merged.stmts);
        block.terminator = merged.terminator;
        changed = true;
    }
    changed
}

/// Removes the blocks control can't reach from the entry block, `bb0`.
fn remove_unreachable(body: &mut Body) -> bool {
    let entry = Id::new(0);
    let mut reachable = HashSet::from([entry]);
    let mut todo = vec![entry];
    while let Some(block) = todo.pop() {
        for next in body.block(block).terminator.kind.successors() {
            if reachable.insert(next) {
                todo.push(next);
            }
        }
    }
    let before = body.blocks.len();
    body.blocks.retain(|id, _| reachable.contains(&id));
    body.blocks.len() != before
}
