//! Where the program uses a generic function's instance: for what's said while compiling one, which may be in a
//! package, by way of others of the package's.

use crate::{Said, Step, Working};
use som_base::Span;
use som_mir::*;
use std::collections::{HashMap, HashSet, VecDeque};

pub(crate) struct Uses<'a> {
    own: &'a dyn Fn(&Span) -> bool,
    /// Who names each function, and where: found out once something's asked.
    callers: Option<HashMap<FuncId, Vec<(FuncId, Span)>>>,
}

impl<'a> Uses<'a> {
    pub fn by(own: &'a dyn Fn(&Span) -> bool) -> Uses<'a> {
        Uses { own, callers: None }
    }

    /// The uses that lead from `instance` out to the nearest code of the program's own, through other
    /// instances: what a function that isn't generic uses is its own affair. With none, the first use of it.
    pub fn of(&mut self, mir: &Mir, instance: FuncId) -> Vec<Working> {
        let callers = self.callers.get_or_insert_with(|| callers(mir));
        let mut todo = VecDeque::from([(instance, Vec::new())]);
        let mut seen = HashSet::from([instance]);
        let mut first = Vec::new();
        while let Some((used, path)) = todo.pop_front() {
            for (user, span) in callers.get(&used).into_iter().flatten() {
                let mut path: Vec<Working> = path.clone();
                path.push(Working {
                    name: mir.funcs[used].name.clone(),
                    span: span.clone(),
                    step: Step::Instance,
                });
                if (self.own)(span) {
                    return path;
                }
                if first.is_empty() {
                    first = path.clone();
                }
                if is_instance(&mir.funcs[*user]) && seen.insert(*user) {
                    todo.push_back((*user, path));
                }
            }
        }
        first
    }
}

/// Whether `func` is a generic function's instance, by its name, `size<9>`, or a closure, which may be in one.
fn is_instance(func: &Function) -> bool {
    func.name.contains('<') || func.name.starts_with("closure_") || func.name.starts_with("callback_")
}

fn callers(mir: &Mir) -> HashMap<FuncId, Vec<(FuncId, Span)>> {
    let mut callers: HashMap<FuncId, Vec<(FuncId, Span)>> = HashMap::new();
    for (user, func) in mir.funcs.iter_with_ids() {
        let Some(body) = &func.body else {
            continue;
        };
        for statement in body.blocks.iter().flat_map(|b| &b.stmts) {
            let StatementKind::Assign(_, rvalue) = &statement.kind else {
                continue;
            };
            let called = match rvalue {
                Rvalue::Call { func, .. } => Some(*func),
                _ => None,
            };
            let taken = rvalue.operands().into_iter().filter_map(|operand| match operand {
                Operand::Const(Const { kind: ConstKind::Func(id), .. }) => Some(*id),
                _ => None,
            });
            for used in called.into_iter().chain(taken) {
                callers.entry(used).or_default().push((user, statement.span.clone()));
            }
        }
    }
    callers
}

/// Of `said`, by the program or what it's made after, what's about the program's `own` code: each where that is, in
/// the order it's written.
pub fn of_program(mir: &Mir, said: impl IntoIterator<Item = Said>, own: &dyn Fn(&Span) -> bool) -> Vec<Said> {
    let mut uses = Uses::by(own);
    let mut found: Vec<Said> = Vec::new();
    for mut said in said {
        if let Some(instance) = said.instance {
            said.trace.extend(uses.of(mir, instance));
        }
        if said.point_into(own) && !found.contains(&said) {
            found.push(said);
        }
    }
    found.sort_by_key(Said::place);
    found
}
