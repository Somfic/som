//! What a library's check lowered, saved with it, for every program that uses it to take
//! instead of lowering it again: by the orphan rule, a function of the library's, or of what
//! it uses, with types from no further away, lowers the same in any program (see
//! `som_resolve`'s `check_orphan`).
//!
//! A body is saved with the function it's an instance of, and its type arguments: what a
//! program asks for when it reaches it. Its types are written in a table of their own, and
//! each function it names as how that was asked for (an [`Origin`]), which a program asks for
//! the same way, so whatever asking for it does is done there too: the iterator `next` it
//! dispatches to is a loop's step, a drop glue's type has `Drop`. A body that makes an `any`
//! isn't saved: that adds to the program what no function holds.

use crate::{Job, Lowerer, Owner, Side};
use som_ast::{Func, Id};
use som_mir::{Body, FuncId, TypeId};
use som_typeck::Ty;
use std::collections::HashMap;
use std::sync::Arc;
use som_base::late::Late;

/// A unit's lowered functions, as its check lowered them.
#[derive(serde::Serialize, serde::Deserialize, Default)]
pub struct Saved {
    /// `--profile` takes `@if PROFILING`'s other branch: what's saved without it is of no
    /// use with it.
    profiling: bool,
    /// `--check-proofs` lowers code that checks what the prover showed: what's saved with it
    /// is of no use without it, and the other way round.
    check_proofs: bool,
    /// The types its functions name, each in terms of those before it.
    types: Vec<Ty>,
    funcs: Vec<SavedFunc>,
}

impl Saved {
    pub fn is_empty(&self) -> bool {
        self.funcs.is_empty()
    }

    pub fn len(&self) -> usize {
        self.funcs.len()
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedFunc {
    side: Side,
    func: Id<Func>,
    /// In [`Saved::types`].
    args: Vec<TypeId>,
    /// Its types are in [`Saved::types`], and its functions are the [`Origin`]s, by place.
    body: Late<(Body, Vec<Origin>)>,
}

/// How a function was asked for, which asked for again the same way gives it again. Its
/// types are where its function's are: in the lowerer's table, or a [`Saved`]'s.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub(crate) enum Origin {
    Instance(Side, Id<Func>, Vec<TypeId>),
    DropGlue(Side, TypeId),
    ClosureInstance(Side, TypeId),
    ClosureFunction(Side, TypeId),
    AnyGlue(Side, TypeId),
    Init(Side, Id<som_ast::Const>, Owner),
    Failed(Side),
    Overflowed(Side),
}

impl Origin {
    /// Whether it's of a unit before `program`, with types that all are, as `ty` says.
    pub(crate) fn is_before(&self, program: som_base::UnitId, ty: &mut impl FnMut(TypeId) -> bool) -> bool {
        match self {
            Origin::Instance(_, func, args) => func.unit() < program && args.iter().all(|&t| ty(t)),
            Origin::DropGlue(_, t)
            | Origin::ClosureInstance(_, t)
            | Origin::ClosureFunction(_, t)
            | Origin::AnyGlue(_, t) => ty(*t),
            Origin::Init(_, c, owner) => {
                c.unit() < program
                    && (owner.iter()).all(|(func, args)| func.unit() < program && args.iter().all(|&t| ty(t)))
            }
            Origin::Failed(_) | Origin::Overflowed(_) => true,
        }
    }

    pub(crate) fn map_types(&self, f: &mut impl FnMut(TypeId) -> TypeId) -> Origin {
        let mut all = |types: &[TypeId]| types.iter().map(|&t| f(t)).collect::<Vec<_>>();
        match self {
            Origin::Instance(s, func, args) => Origin::Instance(*s, *func, all(args)),
            Origin::DropGlue(s, t) => Origin::DropGlue(*s, all(&[*t])[0]),
            Origin::ClosureInstance(s, t) => Origin::ClosureInstance(*s, all(&[*t])[0]),
            Origin::ClosureFunction(s, t) => Origin::ClosureFunction(*s, all(&[*t])[0]),
            Origin::AnyGlue(s, t) => Origin::AnyGlue(*s, all(&[*t])[0]),
            Origin::Init(s, c, owner) => Origin::Init(
                *s,
                *c,
                owner.as_ref().map(|(func, args)| (*func, all(args))),
            ),
            Origin::Failed(s) => Origin::Failed(*s),
            Origin::Overflowed(s) => Origin::Overflowed(*s),
        }
    }
}

/// While lowering: what's saved is found by, and what's to be saved recorded.
#[derive(Default)]
pub(crate) struct Cache {
    saved: Vec<Arc<Saved>>,
    /// Each saved function, by its side and function: which `saved`, and which of its
    /// functions.
    index: HashMap<(Side, Id<Func>), Vec<(usize, usize)>>,
    /// Each of a `saved`'s types as the lowerer's table has it, once it's asked.
    interned: Vec<Vec<Option<TypeId>>>,
    /// Whether to record what's lowered, for [`Lowerer::saved`].
    pub(crate) saving: bool,
    /// Whether to record how each function is asked for, for [`Lowerer::roots`].
    pub(crate) asking: bool,
    pub(crate) origins: HashMap<FuncId, Origin>,
    /// Each instance lowered here, not taken from `saved`: with its body as it was built, if
    /// it can be saved.
    pub(crate) built: Vec<(FuncId, Side, Id<Func>, Vec<TypeId>, Option<Body>)>,
}

impl Cache {
    pub(crate) fn new(
        saved: &[Arc<Saved>],
        profiling: bool,
        check_proofs: bool,
        saving: bool,
    ) -> Cache {
        let saved: Vec<Arc<Saved>> = (saved.iter())
            .filter(|s| {
                s.profiling == profiling && s.check_proofs == check_proofs && !s.funcs.is_empty()
            })
            .cloned()
            .collect();
        let mut index: HashMap<(Side, Id<Func>), Vec<(usize, usize)>> = HashMap::new();
        for (s, unit) in saved.iter().enumerate() {
            for (f, func) in unit.funcs.iter().enumerate() {
                index.entry((func.side, func.func)).or_default().push((s, f));
            }
        }
        let interned = saved.iter().map(|s| vec![None; s.types.len()]).collect();
        Cache {
            saved,
            index,
            interned,
            saving,
            asking: saving,
            origins: HashMap::new(),
            built: Vec::new(),
        }
    }
}

impl Lowerer<'_> {
    /// Records how `id` was asked for, the first time it is.
    fn record(&mut self, id: FuncId, origin: impl FnOnce() -> Origin) {
        if self.cache.asking {
            self.cache.origins.entry(id).or_insert_with(origin);
        }
    }

    pub(super) fn instance(&mut self, func: Id<Func>, type_args: Vec<TypeId>) -> FuncId {
        let args = self.cache.asking.then(|| type_args.clone());
        let id = self.create_instance(func, type_args);
        let side = self.side;
        self.record(id, || Origin::Instance(side, func, args.unwrap_or_default()));
        id
    }

    pub(super) fn drop_glue(&mut self, ty: TypeId) -> Option<FuncId> {
        let id = self.create_drop_glue(ty)?;
        let side = self.side;
        self.record(id, || Origin::DropGlue(side, ty));
        Some(id)
    }

    pub(super) fn closure_instance(&mut self, ty: TypeId) -> Option<FuncId> {
        let id = self.create_closure_instance(ty)?;
        let side = self.side;
        self.record(id, || Origin::ClosureInstance(side, ty));
        Some(id)
    }

    pub(super) fn closure_function(&mut self, ty: TypeId) -> Option<FuncId> {
        let id = self.create_closure_function(ty)?;
        let side = self.side;
        self.record(id, || Origin::ClosureFunction(side, ty));
        Some(id)
    }

    pub(super) fn any_glue(&mut self, ty: TypeId) -> FuncId {
        let id = self.create_any_glue(ty);
        let side = self.side;
        self.record(id, || Origin::AnyGlue(side, ty));
        id
    }

    pub(super) fn init(&mut self, c: Id<som_ast::Const>, owner: Owner) -> FuncId {
        let kept = self.cache.asking.then(|| owner.clone());
        let id = self.create_init(c, owner);
        let side = self.side;
        self.record(id, || Origin::Init(side, c, kept.flatten()));
        id
    }

    pub(super) fn failed(&mut self) -> Option<FuncId> {
        let id = self.create_failed()?;
        let side = self.side;
        self.record(id, || Origin::Failed(side));
        Some(id)
    }

    pub(super) fn overflowed(&mut self) -> Option<FuncId> {
        let id = self.create_overflowed()?;
        let side = self.side;
        self.record(id, || Origin::Overflowed(side));
        Some(id)
    }

    /// Asks for what `origin` says, as it was asked for: on its side.
    pub(crate) fn ask(&mut self, origin: Origin) -> Option<FuncId> {
        let side = match &origin {
            Origin::Instance(s, ..)
            | Origin::DropGlue(s, _)
            | Origin::ClosureInstance(s, _)
            | Origin::ClosureFunction(s, _)
            | Origin::AnyGlue(s, _)
            | Origin::Init(s, ..)
            | Origin::Failed(s)
            | Origin::Overflowed(s) => *s,
        };
        let outer = self.set_side(side);
        let id = match origin {
            Origin::Instance(_, func, args) => Some(self.instance(func, args)),
            Origin::DropGlue(_, ty) => self.drop_glue(ty),
            Origin::ClosureInstance(_, ty) => self.closure_instance(ty),
            Origin::ClosureFunction(_, ty) => self.closure_function(ty),
            Origin::AnyGlue(_, ty) => Some(self.any_glue(ty)),
            Origin::Init(_, c, owner) => Some(self.init(c, owner)),
            Origin::Failed(_) => self.failed(),
            Origin::Overflowed(_) => self.overflowed(),
        };
        self.set_side(outer);
        id
    }

    /// The body saved for `func` with `args`, on the side lowered now, taken into this
    /// program: `None` if there's none.
    pub(super) fn saved_body(&mut self, func: Id<Func>, args: &[TypeId]) -> Option<Body> {
        let candidates = self.cache.index.get(&(self.side, func))?.clone();
        let (s, f) = candidates.into_iter().find(|&(s, f)| {
            let unit = self.cache.saved[s].clone();
            let saved = &unit.funcs[f];
            saved.args.len() == args.len()
                && (saved.args.iter().zip(args)).all(|(&a, &b)| self.find_saved(s, a) == Some(b))
        })?;
        let unit = self.cache.saved[s].clone();
        let saved = &unit.funcs[f];
        let (body, asked) = saved.body.get();
        let mut refs = Vec::with_capacity(asked.len());
        for origin in asked {
            let origin = origin.map_types(&mut |t| self.intern_saved(s, t));
            refs.push(self.ask(origin)?);
        }
        let mut body = body.clone();
        let mut types = Vec::new();
        body.map_ids(
            &mut |t| {
                let t = self.intern_saved(s, t);
                types.push(t);
                t
            },
            &mut |f| refs[f.index()],
        );
        // The structs its types are, made as lowering it would have.
        types.sort_unstable();
        types.dedup();
        for ty in types {
            self.make_structs_in(ty);
        }
        Some(body)
    }

    /// Saved type `ty` of `saved[s]`, as the lowerer's table has it, if it has it.
    fn find_saved(&mut self, s: usize, ty: TypeId) -> Option<TypeId> {
        if let Some(found) = self.cache.interned[s][ty.index()] {
            return Some(found);
        }
        let saved = &self.cache.saved[s].types[ty.index()];
        let mut missing = false;
        let children = saved.children();
        let mut found = HashMap::new();
        for child in children {
            match self.find_saved(s, child) {
                Some(t) => {
                    found.insert(child, t);
                }
                None => missing = true,
            }
        }
        if missing {
            return None;
        }
        let saved = self.cache.saved[s].types[ty.index()].map_children(|c| found[&c]);
        let id = self.mir.types.find(&saved)?;
        self.cache.interned[s][ty.index()] = Some(id);
        Some(id)
    }

    /// Saved type `ty` of `saved[s]`, made in the lowerer's table if it isn't there.
    fn intern_saved(&mut self, s: usize, ty: TypeId) -> TypeId {
        if let Some(found) = self.cache.interned[s][ty.index()] {
            return found;
        }
        let saved = self.cache.saved[s].types[ty.index()].clone();
        let mut mapped = HashMap::new();
        for child in saved.children() {
            let t = self.intern_saved(s, child);
            mapped.insert(child, t);
        }
        let id = self.mir.types.intern(saved.map_children(|c| mapped[&c]));
        self.cache.interned[s][ty.index()] = Some(id);
        id
    }

    /// What's to be saved of what was lowered: each instance's body lowered here, but those
    /// naming a function that wasn't asked for in a way that can be asked again.
    pub(super) fn saved(&self) -> Saved {
        let mut out = Saved {
            profiling: self.ast.profiling,
            check_proofs: self.ast.check_proofs,
            types: Vec::new(),
            funcs: Vec::new(),
        };
        let mut exported: HashMap<TypeId, TypeId> = HashMap::new();
        for (_, side, func, args, body) in &self.cache.built {
            let Some(mut body) = body.clone() else {
                continue;
            };
            // What it calls, each once, in the order it's met.
            let mut refs: Vec<FuncId> = Vec::new();
            let mut unknown = false;
            body.map_ids(&mut |t| t, &mut |f| {
                if !self.cache.origins.contains_key(&f) {
                    unknown = true;
                }
                let at = refs.iter().position(|&r| r == f).unwrap_or_else(|| {
                    refs.push(f);
                    refs.len() - 1
                });
                Id::new(at)
            });
            if unknown {
                continue;
            }
            let mut export = |t: TypeId| export_type(&self.mir.types, t, &mut out.types, &mut exported);
            body.map_ids(&mut export, &mut |f| f);
            let refs = (refs.iter())
                .map(|f| self.cache.origins[f].map_types(&mut export))
                .collect();
            let args = args.iter().map(|&t| export(t)).collect();
            out.funcs.push(SavedFunc {
                side: *side,
                func: *func,
                args,
                body: Late::new((body, refs)),
            });
        }
        out
    }
}

/// `ty` of `types`, in `out`, after the types it's made of: where it is there.
pub(crate) fn export_type(
    types: &som_typeck::TypeTable,
    ty: TypeId,
    out: &mut Vec<Ty>,
    exported: &mut HashMap<TypeId, TypeId>,
) -> TypeId {
    if let Some(&done) = exported.get(&ty) {
        return done;
    }
    let mut mapped = HashMap::new();
    for child in types.get(ty).children() {
        mapped.insert(child, export_type(types, child, out, exported));
    }
    let local = Id::new(out.len());
    out.push(types.get(ty).map_children(|c| mapped[&c]));
    exported.insert(ty, local);
    local
}

/// Whether `job` is one whose body can be saved, and found saved: an instance's.
pub(crate) fn instance_of(job: &Job) -> Option<(Id<Func>, &[TypeId])> {
    match job {
        Job::Func(func, args) => Some((*func, args)),
        _ => None,
    }
}
