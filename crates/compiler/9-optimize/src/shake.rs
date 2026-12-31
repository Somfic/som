//! Tree shaking: removes the functions and structs a program never uses.
//!
//! Starting from the entry point, a function is used if a used function calls it
//! or takes it as a value, and a struct is used if a used function's locals or
//! signature mention it, or a used struct contains or points to it. Everything
//! else is dropped, so the output has no declarations for the hundreds of functions a
//! header import brings in, only for the few the program calls.
//!
//! Functions live in an arena, so removing some leaves the others' ids, and every
//! call to them, as they were.

use som_mir::*;
use std::collections::HashSet;

/// Removes everything `mir` can't reach from its entry point. A program without
/// one (a library) is left as it is. A base's functions and structs stay ([`Mir::after`]), and those
/// used that aren't compiled are noted.
pub fn shake(mir: &mut Mir) {
    let Some((entry, _)) = mir.funcs.iter_with_ids().find(|(_, f)| f.is_entry) else {
        return;
    };
    let funcs = used_funcs(mir, entry);
    let own = mir.funcs.unit();
    if own == 0 {
        let structs = used_structs(mir, &funcs);
        mir.retain_structs(|s| structs.contains(&(s.def, s.args.clone())));
    }
    mir.funcs.retain(|id, _| funcs.contains(&id));
    mir.also = funcs.into_iter().filter(|id| id.unit() != own).collect();
}

/// The functions `mir` runs, from its entry point: `None` if it has none.
pub fn run(mir: &Mir) -> Option<HashSet<FuncId>> {
    let (entry, _) = mir.funcs.iter_with_ids().find(|(_, f)| f.is_entry)?;
    Some(used_funcs(mir, entry))
}

/// The functions reachable from `entry`.
fn used_funcs(mir: &Mir, entry: FuncId) -> HashSet<FuncId> {
    let mut roots = vec![entry];
    // Called by C's `main` with what `fn main() -> !` gives.
    if let Some(exit) = mir.main_exit
        && mir.func(entry).ret == mir.func(exit).params[0]
    {
        roots.push(exit);
    }
    reached(mir, roots)
}

/// The functions `roots` run, themselves among them, but those a base has compiled, which run
/// only what it has too.
pub(crate) fn reached(mir: &Mir, roots: Vec<FuncId>) -> HashSet<FuncId> {
    let mut todo: Vec<FuncId> = roots.into_iter().filter(|id| !mir.compiled.contains(id)).collect();
    let mut used: HashSet<FuncId> = todo.iter().copied().collect();
    while let Some(id) = todo.pop() {
        let Some(body) = &mir.func(id).body else {
            continue;
        };
        for callee in referenced(body) {
            if !mir.compiled.contains(&callee) && used.insert(callee) {
                todo.push(callee);
            }
        }
    }
    used
}

/// The functions `body` calls or takes as values.
fn referenced(body: &Body) -> Vec<FuncId> {
    let mut found = Vec::new();
    for block in &body.blocks {
        for stmt in &block.stmts {
            if let StatementKind::Drop { glue, .. } = &stmt.kind {
                found.push(*glue);
                continue;
            }
            let StatementKind::Assign(_, rvalue) = &stmt.kind else {
                continue;
            };
            if let Rvalue::Call { func, .. } = rvalue {
                found.push(*func);
            }
            let operands = rvalue.operands();
            for op in operands {
                if let Operand::Const(value) = op {
                    held(&value.kind, &mut found);
                }
            }
        }
    }
    found
}

/// Adds the functions in a constant to `found`: itself, or those a struct or an array holds.
fn held(value: &ConstKind, found: &mut Vec<FuncId>) {
    match value {
        ConstKind::Func(id) => found.push(*id),
        ConstKind::Aggregate(parts) => parts.iter().for_each(|part| held(&part.kind, found)),
        _ => {}
    }
}

/// The structs the used functions mention, and the structs those contain or point to, each
/// with its type arguments.
fn used_structs(mir: &Mir, funcs: &HashSet<FuncId>) -> HashSet<(DefId, Vec<TypeId>)> {
    let mut types = Vec::new();
    for &id in funcs {
        let func = mir.func(id);
        types.extend(func.params.iter().copied());
        types.push(func.ret);
        if let Some(body) = &func.body {
            // Struct literals are assigned to locals, so their types are here too.
            types.extend(body.locals.iter().map(|l| l.ty));
        }
    }
    let mut used = HashSet::new();
    let mut seen = HashSet::new();
    while let Some(ty) = types.pop() {
        if !seen.insert(ty) {
            continue;
        }
        let t = mir.types.get(ty);
        types.extend(t.children());
        if let Ty::Struct(def, args) = t
            && used.insert((*def, args.clone()))
        {
            types.extend(mir.struct_def(*def, args).fields.iter().map(|&(_, ty)| ty));
        }
    }
    used
}
