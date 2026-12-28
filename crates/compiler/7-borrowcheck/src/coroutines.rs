//! Functions that `yields`, made to stop and go on. The parser writes one out as a function given
//! its `loads::Coroutine`, whose `yield`s are calls of `som::coroutine::suspend` (`2-parser/src/coroutine.rs`).
//!
//! [`check`] finds the references held over a `yield`: what they're to may be moved with the coroutine,
//! or not be there any more once it goes on.
//!
//! [`split`] then makes each `yield` a return. What's read after it is kept in the coroutine, in fields
//! added to its struct, and the function starts by going to where it stopped. That's only after borrow
//! checking, which sees it as the one function it's written as.

use som_base::Span;
use som_mir::builtins::{Implementation, implementation};
use som_mir::*;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::liveness::Liveness;
use crate::{BorrowError, FnChecker};

/// Whether `stmt` is where a coroutine stops.
fn suspends(mir: &Mir, stmt: &Statement) -> bool {
    matches!(&stmt.kind, StatementKind::Assign(_, Rvalue::Call { func, .. })
        if mir.funcs[*func].builtin.map(implementation) == Some(Implementation::Suspend))
}

/// A `yield`: the block and statement it's at, and the locals that may be read after it. Not the
/// parameters, which it's given anew.
struct Stop {
    block: usize,
    stmt: usize,
    held: BTreeSet<Local>,
}

fn stops(mir: &Mir, body: &Body) -> Vec<Stop> {
    let at: Vec<(usize, usize)> = (body.blocks.iter().enumerate())
        .flat_map(|(b, block)| {
            let calls = block
                .stmts
                .iter()
                .enumerate()
                .filter(|(_, stmt)| suspends(mir, stmt));
            calls.map(move |(s, _)| (b, s))
        })
        .collect();
    if at.is_empty() {
        return Vec::new();
    }
    let liveness = Liveness::new(body, |local| local.index() > body.arg_count);
    (at.into_iter())
        .map(|(block, stmt)| {
            let mut held = liveness.after_each(body, block).swap_remove(stmt);
            held.retain(|local| local.index() > body.arg_count);
            if let StatementKind::Assign(place, _) = &body.blocks[Id::new(block)].stmts[stmt].kind {
                held.remove(&place.local);
            }
            Stop { block, stmt, held }
        })
        .collect()
}

/// Reports each reference held over a `yield`, once.
pub(crate) fn check(mir: &Mir, body: &Body, errors: &mut Vec<BorrowError>) {
    let stops = stops(mir, body);
    if stops.is_empty() {
        return;
    }
    let types = FnChecker::new(mir, body);
    let mut said = HashSet::new();
    for stop in stops {
        for &local in &stop.held {
            let decl = body.local(local);
            if types.has_ref(decl.ty) && said.insert(local) {
                errors.push(BorrowError::HeldOverYield {
                    name: decl.name.clone(),
                    made_at: decl.span.clone(),
                    yields_at: body.blocks[Id::new(stop.block)].stmts[stop.stmt]
                        .span
                        .clone(),
                    used_at: first_read(body, stop.block, stop.stmt + 1, local),
                });
            }
        }
    }
}

/// Where `local` is first read from statement `s` of block `b` on, along any path.
fn first_read(body: &Body, b: usize, s: usize, local: Local) -> Option<Span> {
    let mut queue = std::collections::VecDeque::from([(b, s)]);
    let mut seen = HashSet::new();
    while let Some((b, from)) = queue.pop_front() {
        let block = &body.blocks[Id::new(b)];
        for stmt in block.stmts.iter().skip(from) {
            let read = match &stmt.kind {
                StatementKind::Assign(to, rvalue) => {
                    !to.projection.is_empty() && to.local == local
                        || rvalue
                            .places()
                            .iter()
                            .any(|p| p.locals().any(|l| l == local))
                }
                _ => false,
            };
            if read {
                let at = stmt.reads.iter().find(|(place, _)| place.local == local);
                return Some(at.map_or(&stmt.span, |(_, span)| span).clone());
            }
        }
        for next in block.terminator.kind.successors() {
            if seen.insert(next.index()) {
                queue.push_back((next.index(), 0));
            }
        }
    }
    None
}

/// Makes each coroutine's function return at its `yield`s, and go on from them when it's called again.
/// One that would hold itself, which has no size, is an error.
pub fn split(mir: &mut Mir) -> Vec<BorrowError> {
    let coroutines: Vec<(FuncId, Vec<Stop>)> = (mir.funcs.own_with_ids())
        .filter_map(|(id, func)| {
            let stops = stops(mir, func.body.as_ref()?);
            (!stops.is_empty()).then_some((id, stops))
        })
        .collect();
    let mut errors = Vec::new();
    for (func, stops) in coroutines {
        let Ty::Ref { to: coroutine, .. } = *mir.types.get(mir.funcs[func].params[0]) else {
            unreachable!("a coroutine's function is given it first")
        };
        let fields = keep(mir, func, coroutine, &stops);
        split_one(mir, func, coroutine, &stops, &fields);
        if holds(mir, coroutine, coroutine, &mut HashSet::new()) {
            errors.push(BorrowError::CoroutineInItself {
                span: mir.funcs[func].span.clone(),
            });
        }
    }
    fill_new(mir);
    errors
}

/// Gives the struct `coroutine` a field for what's held over the `yield`s of `func`: which, of each
/// local. Two of one type that aren't both held over the same one share theirs.
fn keep(mir: &mut Mir, func: FuncId, coroutine: TypeId, stops: &[Stop]) -> BTreeMap<Local, usize> {
    let mut held: BTreeMap<Local, BTreeSet<usize>> = BTreeMap::new();
    for (i, stop) in stops.iter().enumerate() {
        for &local in &stop.held {
            held.entry(local).or_default().insert(i);
        }
    }
    let locals = &mir.funcs[func].body.as_ref().expect("it has stops").locals;
    let mut kept: Vec<(TypeId, BTreeSet<usize>)> = Vec::new();
    let mut slots = BTreeMap::new();
    for (local, over) in held {
        let ty = locals[local].ty;
        let free = kept
            .iter()
            .position(|(t, taken)| *t == ty && taken.is_disjoint(&over));
        let slot = free.unwrap_or_else(|| {
            kept.push((ty, BTreeSet::new()));
            kept.len() - 1
        });
        kept[slot].1.extend(over);
        slots.insert(local, slot);
    }
    let Ty::Struct(def, args) = mir.types.get(coroutine).clone() else {
        unreachable!("a coroutine is a struct")
    };
    let fields = &mut mir.struct_def_mut(def, &args).fields;
    let first = fields.len();
    fields.extend(
        kept.into_iter()
            .enumerate()
            .map(|(i, (ty, _))| (format!("kept_{i}"), ty)),
    );
    slots
        .into_iter()
        .map(|(local, slot)| (local, first + slot))
        .collect()
}

fn split_one(
    mir: &mut Mir,
    func: FuncId,
    coroutine: TypeId,
    stops: &[Stop],
    fields: &BTreeMap<Local, usize>,
) {
    let place_ty = mir
        .project(coroutine, Projection::Field(0))
        .expect("where it is comes first");
    let (bool, ret) = (mir.types.bool, mir.funcs[func].ret);
    let field = |i: usize| {
        Place::local(Id::new(1))
            .project(Projection::Deref)
            .project(Projection::Field(i))
    };
    let number = |n: u32| {
        Operand::Const(Const {
            kind: ConstKind::Int(n.into()),
            ty: place_ty,
        })
    };
    let body = mir.funcs[func].body.as_mut().expect("it has stops");
    let assign = |to: Place, value: Rvalue, span: &Span| Statement {
        kind: StatementKind::Assign(to, value),
        span: span.clone(),
        reads: Vec::new(),
    };

    // From the last, so those before it in a block stay where they are.
    let mut going_on = Vec::new();
    for (i, stop) in stops.iter().enumerate().rev() {
        let number_here = i as u32 + 1;
        let block = &mut body.blocks[Id::new(stop.block)];
        let mut after = block.stmts.split_off(stop.stmt);
        let suspend = after.remove(0);
        let span = suspend.span;
        let StatementKind::Assign(dropped, _) = suspend.kind else {
            unreachable!("a `yield` is a call")
        };
        for local in &stop.held {
            let value = Rvalue::Use(Operand::Move(Place::local(*local)));
            block.stmts.push(assign(field(fields[local]), value, &span));
        }
        block
            .stmts
            .push(assign(field(0), Rvalue::Use(number(number_here)), &span));
        let nothing = Operand::Const(Const {
            kind: ConstKind::Zeroed,
            ty: ret,
        });
        block
            .stmts
            .push(assign(Place::local(RETURN), Rvalue::Use(nothing), &span));
        let returns = Terminator {
            kind: TerminatorKind::Return,
            span: span.clone(),
        };
        let terminator = std::mem::replace(&mut block.terminator, returns);

        let mut stmts: Vec<Statement> = (stop.held.iter())
            .map(|local| {
                let value = Rvalue::Use(Operand::Move(field(fields[local])));
                assign(Place::local(*local), value, &span)
            })
            .collect();
        stmts.push(assign(
            field(0),
            Rvalue::Use(number(som_lang::COROUTINE_DONE)),
            &span,
        ));
        stmts.push(assign(dropped, Rvalue::Use(Operand::Copy(field(1))), &span));
        stmts.extend(after);
        going_on.push((number_here, body.blocks.alloc(Block { stmts, terminator })));
    }

    // The first block goes to where it stopped: what was first is one after it.
    let first = &mut body.blocks[Id::new(0)];
    let span = first.terminator.span.clone();
    let start = Block {
        stmts: std::mem::take(&mut first.stmts),
        terminator: first.terminator.clone(),
    };
    let start = body.blocks.alloc(start);
    for block in body.blocks.iter_mut() {
        let targets = match &mut block.terminator.kind {
            TerminatorKind::Goto(to) => vec![to],
            TerminatorKind::Branch {
                then, otherwise, ..
            } => vec![then, otherwise],
            TerminatorKind::Return | TerminatorKind::Unreachable => Vec::new(),
        };
        for to in targets {
            if to.index() == 0 {
                *to = start;
            }
        }
    }
    let mut next = start;
    for (at, (number_here, block)) in going_on.iter().enumerate() {
        let is_here = body.locals.alloc(LocalDecl {
            ty: bool,
            name: None,
            mutable: false,
            span: span.clone(),
            fixed: false,
        });
        let compare = Rvalue::Binary {
            op: BinOp::Equals,
            lhs: Operand::Copy(field(0)),
            rhs: number(*number_here),
        };
        let compared = Block {
            stmts: vec![assign(Place::local(is_here), compare, &span)],
            terminator: Terminator {
                kind: TerminatorKind::Branch {
                    condition: Operand::Copy(Place::local(is_here)),
                    then: *block,
                    otherwise: next,
                },
                span: span.clone(),
            },
        };
        match at + 1 == going_on.len() {
            true => body.blocks[Id::new(0)] = compared,
            false => next = body.blocks.alloc(compared),
        }
    }
}

/// Whether a `ty` has a `looked_for` in it, not behind a pointer.
fn holds(mir: &Mir, ty: TypeId, looked_for: TypeId, seen: &mut HashSet<TypeId>) -> bool {
    let parts: Vec<TypeId> = match mir.types.get(ty) {
        Ty::Struct(def, args) => mir
            .struct_def(*def, args)
            .fields
            .iter()
            .map(|&(_, ty)| ty)
            .collect(),
        Ty::Optional(inner) | Ty::Array { element: inner, .. } => vec![*inner],
        _ => return false,
    };
    parts
        .into_iter()
        .any(|part| part == looked_for || seen.insert(part) && holds(mir, part, looked_for, seen))
}

/// Has each coroutine made start with nothing in the fields for what it holds.
fn fill_new(mir: &mut Mir) {
    let grown: Vec<StructDef> = (mir.structs.iter())
        .filter(|s| {
            s.fields
                .first()
                .is_some_and(|(name, _)| name == som_lang::COROUTINE_PLACE)
        })
        .cloned()
        .collect();
    if grown.is_empty() {
        return;
    }
    let types = &mir.types;
    for func in mir.funcs.own_mut() {
        let stmts = func
            .body
            .iter_mut()
            .flat_map(|body| body.blocks.iter_mut())
            .flat_map(|b| &mut b.stmts);
        for stmt in stmts {
            if let StatementKind::Assign(_, Rvalue::Struct { ty, fields, .. }) = &mut stmt.kind
                && let Ty::Struct(def, args) = types.get(*ty)
                && let Some(s) = grown.iter().find(|s| s.def == *def && s.args == *args)
            {
                let missing = s.fields[fields.len()..].iter();
                fields.extend(missing.map(|&(_, ty)| {
                    Operand::Const(Const {
                        kind: ConstKind::Zeroed,
                        ty,
                    })
                }));
            }
        }
    }
}
