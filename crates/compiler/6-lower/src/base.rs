//! Lowering a program in two parts, so a build after an edit does only the second again: what
//! the program reaches of its packages, the *base*, and then the program's own functions after
//! it ([`Mir::after`]).
//!
//! What goes in the base is found by lowering the program's own functions first: every function they
//! ask for in terms of its packages alone, which isn't lowered then ([`Roots`]). By the
//! orphan rule these lower the same whatever the program is (see `cache`), so the base is
//! lowered from them with an empty program, checked as any other, and kept for as long as the
//! packages stay as they are. A program that then reaches more of its packages lowers that
//! itself, as its own.

use crate::cache::{Origin, export_type};
use crate::{Instances, Lowerer, Side};
use som_ast::{Func, Id};
use som_base::UnitId;
use som_mir::{Const, ConstKind, FuncId, Mir, Operand, Ty, TypeId, TypeTable};
use som_resolve::DefId;
use som_typeck::{Typed, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// What a base's lowering had asked for, for a program's to go on from.
#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
pub struct Kept {
    instances: HashMap<(Id<Func>, Vec<TypeId>), FuncId>,
    parked: HashMap<Side, Instances>,
    inits: HashMap<(Id<som_ast::Const>, crate::Owner), FuncId>,
    #[serde(skip)]
    instance_typed: HashMap<(Id<Func>, Vec<TypeId>), Arc<Typed>>,
    /// The instances it has none of `instance_typed` for, as it was read from a file: checked again
    /// if what they are is asked for.
    unchecked: Arc<HashSet<(Id<Func>, Vec<TypeId>)>>,
    failed: Option<Option<FuncId>>,
    overflowed: Option<Option<FuncId>>,
    drop_glues: HashMap<TypeId, Option<FuncId>>,
    any_calls: HashMap<(Id<Func>, Vec<TypeId>), FuncId>,
    any_drops: HashMap<TypeId, FuncId>,
    any_methods_of: HashMap<(Id<Func>, Vec<TypeId>), FuncId>,
    closure_instances: HashMap<(Id<som_ast::Expr>, Vec<TypeId>), FuncId>,
    closure_functions: HashMap<(Id<som_ast::Expr>, Vec<TypeId>, Side), FuncId>,
    /// Its functions given their caller's location (see `caller`), which what calls them passes.
    pub(crate) tracked: HashSet<FuncId>,
}

/// What to lower a program after.
#[derive(Clone, Copy)]
pub struct Base<'a> {
    pub kept: &'a Kept,
    pub mir: &'a Mir,
}

/// What a program asked for of its packages, to make its base from.
#[derive(Default)]
pub struct Roots {
    /// The types its functions name, each in terms of those before it.
    types: Vec<Ty>,
    origins: Vec<Origin>,
    /// The program's function for each of `origins`.
    funcs: Vec<FuncId>,
    /// Which of `origins` the program runs, to be compiled: the others are lowered, as the
    /// program's functions that nothing calls ask for them.
    run: Vec<bool>,
    /// Which of `origins` the program takes as a value, so they can't be given a caller's location.
    values: Vec<usize>,
}

impl Roots {
    /// Of what `mir` was lowered with, `asked`, all that's of the units before `program`, in
    /// terms of them alone.
    fn of(asked: HashMap<FuncId, Origin>, mir: &Mir, program: UnitId) -> Roots {
        let mut asked: Vec<(FuncId, Origin)> = asked.into_iter().collect();
        asked.sort_by_key(|(id, _)| *id);
        let mut values = HashSet::new();
        for (_, func) in mir.funcs.iter_with_ids() {
            values.extend(func.body.iter().flat_map(taken));
        }
        let mut before = HashMap::new();
        let mut exported = HashMap::new();
        let mut roots = Roots::default();
        for (id, origin) in asked {
            if !origin.is_before(program, &mut |ty| is_before(&mir.types, ty, program, &mut before)) {
                continue;
            }
            if values.contains(&id) {
                roots.values.push(roots.origins.len());
            }
            roots.funcs.push(id);
            roots.run.push(true);
            roots.origins.push(origin.map_types(&mut |ty| {
                export_type(&mir.types, ty, &mut roots.types, &mut exported)
            }));
        }
        roots
    }

    /// Notes which the program runs, those `runs` says of its functions.
    pub fn note_run(&mut self, runs: impl Fn(FuncId) -> bool) {
        self.run = self.funcs.iter().map(|&id| runs(id)).collect();
    }
}

/// The functions `body` takes as values.
pub(crate) fn taken(body: &som_mir::Body) -> impl Iterator<Item = FuncId> {
    body.operands().into_iter().filter_map(|operand| match operand {
        Operand::Const(Const { kind: ConstKind::Func(id), .. }) => Some(*id),
        _ => None,
    })
}

/// Whether everything `ty` names is of a unit before `program`.
fn is_before(types: &TypeTable, ty: TypeId, program: UnitId, known: &mut HashMap<TypeId, bool>) -> bool {
    if let Some(&before) = known.get(&ty) {
        return before;
    }
    let own = |def: &DefId| def.unit() < program;
    let parts = types.parts(ty);
    let named = match parts {
        Ty::Struct(def, _) | Ty::FnItem(def, _) => own(def),
        Ty::Value(Value::Variant(def)) => own(def),
        Ty::Param(_) | Ty::Var(_) | Ty::Error | Ty::Call(..) | Ty::Closure(..) | Ty::Any(..) | Ty::Assoc { .. } => false,
        _ => true,
    };
    let before = named && parts.children().into_iter().all(|child| is_before(types, child, program, known));
    known.insert(ty, before);
    before
}

impl<'a> Lowerer<'a> {
    /// Goes on from `base`.
    pub(crate) fn after(&mut self, base: Base) {
        let types = std::mem::take(&mut self.mir.types);
        let (profiling, only) = (self.mir.profiling, self.mir.profile_only.take());
        self.mir = Mir::after(base.mir, types);
        self.mir.profiling = profiling;
        self.mir.profile_only = only;
        self.made = base.mir.types.count();
        let kept = base.kept.clone();
        self.instances = kept.instances;
        self.parked = kept.parked;
        self.inits = kept.inits;
        self.instance_typed = kept.instance_typed;
        self.unchecked = kept.unchecked;
        self.failed = kept.failed;
        self.overflowed = kept.overflowed;
        self.drop_glues = kept.drop_glues;
        self.any_calls = kept.any_calls;
        self.any_drops = kept.any_drops;
        self.any_methods_of = kept.any_methods_of;
        self.closure_instances = kept.closure_instances;
        self.closure_functions = kept.closure_functions;
        self.tracked = kept.tracked;
    }

    /// Whether `id` is only looked for, not lowered: a function of the packages alone.
    pub(crate) fn is_scouted(&mut self, id: FuncId) -> bool {
        let (Some(known), Some(origin)) = (&mut self.scouting, self.cache.origins.get(&id)) else {
            return false;
        };
        let (program, types) = (self.ast.unit, &self.mir.types);
        origin.is_before(program, &mut |ty| is_before(types, ty, program, known))
    }

    /// Lowers what `roots` ask for, and all it reaches: the functions the program runs of them.
    pub(crate) fn run_roots(&mut self, roots: &Roots) -> Vec<FuncId> {
        self.prepare();
        let mut types: Vec<TypeId> = Vec::new();
        for ty in &roots.types {
            let ty = self.mir.types.intern(ty.map_children(|child| types[child.index()]));
            types.push(ty);
            self.make_structs_in(ty);
        }
        let mut asked = Vec::new();
        for (i, origin) in roots.origins.iter().enumerate() {
            let Some(id) = self.ask(origin.map_types(&mut |ty| types[ty.index()])) else {
                continue;
            };
            if roots.run[i] {
                asked.push(id);
            }
            if roots.values.contains(&i) {
                self.as_values.insert(id);
            }
        }
        self.finish();
        asked
    }

    /// Where a program after what's lowered goes on from.
    pub(crate) fn kept(&mut self) -> Kept {
        self.set_side(Side::Cpu);
        Kept {
            instances: std::mem::take(&mut self.instances),
            parked: std::mem::take(&mut self.parked),
            inits: std::mem::take(&mut self.inits),
            unchecked: Arc::new(self.instance_typed.keys().cloned().collect()),
            instance_typed: std::mem::take(&mut self.instance_typed),
            failed: self.failed,
            overflowed: self.overflowed,
            drop_glues: std::mem::take(&mut self.drop_glues),
            any_calls: std::mem::take(&mut self.any_calls),
            any_drops: std::mem::take(&mut self.any_drops),
            any_methods_of: std::mem::take(&mut self.any_methods_of),
            closure_instances: std::mem::take(&mut self.closure_instances),
            closure_functions: std::mem::take(&mut self.closure_functions),
            tracked: std::mem::take(&mut self.tracked),
        }
    }

    /// What a program after this one's packages is made after.
    pub(crate) fn roots(&mut self) -> Roots {
        Roots::of(std::mem::take(&mut self.cache.origins), &self.mir, self.ast.unit)
    }
}
