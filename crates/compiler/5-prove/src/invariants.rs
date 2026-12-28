//! `@contract .len <= .mem.capacity` above a struct: known of every one given, and checked
//! where one is made and at the end of each method that changes one.

use som_ast::{Expr, Func, Id, Pattern, PatternFields, Struct};
use som_resolve::{DefId, DefKind};
use som_typeck::{Ty, TypeId};

use crate::facts::{Cond, Value};
use crate::{Place, ProveError, Prover};

impl Prover<'_> {
    /// The properties `@contract` makes of the struct `ty` is, or refers to: `@contract0`, … .
    fn invariants_of(&self, mut ty: TypeId) -> Vec<Id<Func>> {
        while let Ty::Ref { to, .. } = *self.typed.ty(ty) {
            ty = to;
        }
        let Ty::Struct(owner, _) = *self.typed.ty(ty) else {
            return Vec::new();
        };
        self.contracts_of(owner)
    }

    /// The properties `@contract` makes of struct `owner`, in order.
    pub(crate) fn contracts_of(&self, owner: DefId) -> Vec<Id<Func>> {
        let mut found = Vec::new();
        loop {
            let name = format!("{}{}", som_lang::Builtin::Contract.name(), found.len());
            let Some(&def) = self.names.props(owner, &name).first() else {
                return found;
            };
            let DefKind::Func(func) = self.names.def(def).kind else {
                return found;
            };
            found.push(func);
        }
    }

    /// What invariant `invariant` says of the `ty` at `base`: of an `Array<i32, 4>`, its `N` is 4.
    pub(crate) fn invariant_at(
        &mut self,
        invariant: Id<Func>,
        ty: TypeId,
        base: Value<Place>,
    ) -> Option<Cond<Place>> {
        let body = self.ast.funcs[invariant].body?;
        let this = *self.names.params(invariant).first()?;
        let Ty::Struct(_, args) = self.typed.ty(self.through_ref(ty)) else {
            return None;
        };
        let args = args.clone();
        self.invariant_with(body, this, &args, base)
    }

    /// The same, of one of a type with `args`.
    fn invariant_with(
        &mut self,
        body: Id<Expr>,
        this: DefId,
        args: &[TypeId],
        base: Value<Place>,
    ) -> Option<Cond<Place>> {
        let mut binds = vec![(this, base)];
        let declared = self.through_ref(self.typed.local(this));
        if let Ty::Struct(_, params) = self.typed.ty(declared) {
            for (param, &arg) in params.clone().into_iter().zip(args) {
                if let Ty::Param(def) = *self.typed.ty(param)
                    && matches!(self.typed.ty(arg), Ty::Value(_) | Ty::Param(_))
                    && let Some(value) = self.generic_value(arg)
                {
                    binds.push((def, value));
                }
            }
        }
        let through = move |def: DefId| binds.iter().find(|(d, _)| *d == def).map(|(_, v)| v.clone());
        Some(self.cond(body, true, &through))
    }

    /// After a call that may have changed the `ty` at `base`: what's always so of it.
    pub(crate) fn reassume_invariants(&mut self, ty: TypeId, base: Value<Place>) {
        self.assume_held(ty, base, 0);
    }

    /// At the start of `func`: what's always so of each of its parameters.
    pub(crate) fn assume_invariants(&mut self, func: Id<Func>) {
        for &param in self.names.params(func) {
            let ty = self.typed.local(param);
            self.assume_held(ty, Value::place(Place::var(param)), 0);
        }
    }

    /// What's always so of local `def`'s type, as it's made.
    pub(crate) fn assume_invariants_of_local(&mut self, def: DefId) {
        if let Some(ty) = self.typed.try_local(def) {
            self.assume_held(ty, Value::place(Place::var(def)), 0);
        }
    }

    /// In the arm of a match whose pattern is `pattern`: what's always so of what it binds,
    /// `Set(register, value)`'s `register`.
    pub(crate) fn assume_invariants_bound(&mut self, pattern: Id<Pattern>) {
        match &self.ast.patterns[pattern] {
            Pattern::Binding { .. } => {
                if let Some(def) = self.names.pattern(pattern)
                    && let Some(ty) = self.typed.try_local(def)
                {
                    self.assume_held(ty, Value::place(Place::var(def)), 0);
                }
            }
            Pattern::Failed(inner) => self.assume_invariants_bound(*inner),
            Pattern::Variant { fields, .. } => {
                let inner: Vec<Id<Pattern>> = match fields {
                    PatternFields::Unit => Vec::new(),
                    PatternFields::Tuple(fields) => fields.clone(),
                    PatternFields::Named { fields, .. } => fields.iter().map(|(_, p)| *p).collect(),
                };
                for p in inner {
                    self.assume_invariants_bound(p);
                }
            }
            _ => {}
        }
    }

    /// What's always so of the `ty` at `base`, and of its fields, fields of fields: a
    /// `ListIntoIter`'s `list` is a `List`, whose `len` is at most its room.
    fn assume_held(&mut self, ty: TypeId, base: Value<Place>, depth: usize) {
        self.assume_held_with(ty, &[], base, depth);
    }

    /// The same, of a field's type `ty`, which names its struct's parameters: each is `given`'s.
    fn assume_held_with(&mut self, ty: TypeId, given: &[(DefId, TypeId)], base: Value<Place>, depth: usize) {
        const DEEPEST: usize = 3;
        let Ty::Struct(owner, args) = self.typed.ty(self.through_ref(ty)) else {
            return;
        };
        let owner = *owner;
        let args: Vec<TypeId> = (args.iter())
            .map(|&arg| match *self.typed.ty(arg) {
                Ty::Param(def) => given.iter().find(|(d, _)| *d == def).map_or(arg, |&(_, ty)| ty),
                _ => arg,
            })
            .collect();
        for invariant in self.contracts_of(owner) {
            let (Some(body), Some(&this)) =
                (self.ast.funcs[invariant].body, self.names.params(invariant).first())
            else {
                continue;
            };
            if let Some(cond) = self.invariant_with(body, this, &args, base.clone()) {
                self.facts.assume(&cond);
            }
        }
        let DefKind::Struct(s) = self.names.def(owner).kind else {
            return;
        };
        if depth >= DEEPEST || self.ast.structs[s].is_enum() {
            return;
        }
        let Some((root, path)) = base.into_path() else {
            return;
        };
        let fields: Vec<(Box<str>, TypeId)> = (self.ast.structs[s].fields.iter())
            .zip(self.typed.fields(s))
            .map(|(field, &ty)| (field.name.name.clone(), ty))
            .collect();
        let given: Vec<(DefId, TypeId)> =
            self.names.struct_params(s).iter().copied().zip(args).collect();
        for (name, field_ty) in fields {
            let mut inner = path.clone();
            inner.push(name);
            self.assume_held_with(
                field_ty,
                &given,
                Value::place(Place::Path { root, path: inner }),
                depth + 1,
            );
        }
    }

    /// Where `func`, a method changing its `self`, ends, at `span`: its `@contract`s have to
    /// hold again.
    pub(crate) fn check_invariants_at_end(&mut self, func: Id<Func>, span: &som_base::Span) {
        if !self.takes_mut_self(func) {
            return;
        }
        let Some(&this) = self.names.params(func).first() else {
            return;
        };
        let ty = self.typed.local(this);
        for invariant in self.invariants_of(ty) {
            let Some(cond) = self.invariant_at(invariant, ty, Value::place(Place::var(this))) else {
                continue;
            };
            let cond = self.without_empty(cond);
            if !self.facts.holds(&cond) {
                let never = self.facts.refuted(&cond);
                self.broken(invariant, span.clone(), never, false);
            }
        }
    }

    /// `List { mem, len: 0 }`: its `@contract`s have to hold of what it's made with.
    pub(crate) fn check_invariants_made(&mut self, made: Id<Expr>, root: DefId) {
        let ty = self.typed.expr(made);
        let invariants = self.invariants_of(ty);
        if invariants.is_empty() {
            return;
        }
        let mark = self.facts.mark();
        self.learn_made_fields(root, made);
        for invariant in invariants {
            let Some(cond) = self.invariant_at(invariant, ty, Value::place(Place::var(root))) else {
                continue;
            };
            let cond = self.without_empty(cond);
            if !self.facts.holds(&cond) {
                let never = self.facts.refuted(&cond);
                self.broken(invariant, self.ast.exprs.span(made).clone(), never, true);
            }
        }
        self.facts.forget_since(mark);
    }

    /// `c.at = 9`, outside `C`'s methods: `C`'s `@contract`s have to hold of `c` right after,
    /// as nothing checks them later. A method of `C` may break them till it ends.
    pub(crate) fn check_invariants_written(&mut self, target: Id<Expr>) {
        let mut at = target;
        while let Expr::Field { object, .. } = self.ast.exprs[at] {
            at = object;
            let ty = self.typed.expr(object);
            let invariants = self.invariants_of(ty);
            if invariants.is_empty() || self.in_method_of(ty) {
                continue;
            }
            let span = self.ast.exprs.span(target).clone();
            let owner = self.typed.display(ty, self.names).trim_start_matches(['&', ' ']).to_string();
            let owner = owner.strip_prefix("mut ").unwrap_or(&owner).to_string();
            let base = self.place_of(object);
            for invariant in invariants {
                let cond = base
                    .clone()
                    .and_then(|base| self.invariant_at(invariant, ty, Value::place(base)))
                    .map(|cond| self.without_empty(cond));
                if cond.as_ref().is_some_and(|cond| self.facts.holds(cond)) {
                    continue;
                }
                let never = cond.as_ref().is_some_and(|cond| self.facts.refuted(cond));
                let Some(body) = self.ast.funcs[invariant].body else {
                    continue;
                };
                let declared = self.ast.exprs.span(body).clone();
                self.out.errors.push(ProveError::InvariantBroken {
                    condition: declared.get_text().to_string(),
                    never,
                    made: false,
                    written: Some(owner.clone()),
                    span: span.clone(),
                    declared,
                });
            }
        }
    }

    /// Whether the function being proven is a method of the struct `ty` is, or refers to.
    fn in_method_of(&self, mut ty: TypeId) -> bool {
        while let Ty::Ref { to, .. } = *self.typed.ty(ty) {
            ty = to;
        }
        let Ty::Struct(owner, _) = *self.typed.ty(ty) else {
            return false;
        };
        let Some(func) = self.proving else {
            return false;
        };
        let Some(&this) = self.names.params(func).first() else {
            return false;
        };
        if &*self.names.def(this).name != som_lang::SELF_VALUE {
            return false;
        }
        let mut own = self.typed.local(this);
        while let Ty::Ref { to, .. } = *self.typed.ty(own) {
            own = to;
        }
        matches!(*self.typed.ty(own), Ty::Struct(o, _) if o == owner)
    }

    fn broken(&mut self, invariant: Id<Func>, span: som_base::Span, never: bool, made: bool) {
        let Some(body) = self.ast.funcs[invariant].body else {
            return;
        };
        let declared = self.ast.exprs.span(body).clone();
        self.out.errors.push(ProveError::InvariantBroken {
            condition: declared.get_text().to_string(),
            never,
            made,
            written: None,
            span,
            declared,
        });
    }
}

impl Prover<'_> {
    /// `@contract .register < 16` above variant `index` of enum `strukt`: its functions, taking
    /// the variant's fields.
    fn variant_facts(&self, strukt: Id<Struct>, index: usize) -> Vec<Id<Func>> {
        let variant = &self.ast.structs[strukt].variants()[index];
        let owner = self.names.strukt(strukt);
        (0..)
            .map_while(|i| self.names.method(owner, &variant.fact_name(i)))
            .map_while(|def| match self.names.def(def).kind {
                DefKind::Func(func) => Some(func),
                _ => None,
            })
            .collect()
    }

    /// What fact `fact` says, with each of its variant's fields at `fields`.
    fn variant_fact_at(&mut self, fact: Id<Func>, fields: &[Value<Place>]) -> Option<Cond<Place>> {
        let body = self.ast.funcs[fact].body?;
        let params = self.names.params(fact).to_vec();
        let fields = fields.to_vec();
        let through = move |def: DefId| {
            let at = params.iter().position(|&p| p == def)?;
            fields.get(at).cloned()
        };
        Some(self.cond(body, true, &through))
    }

    /// `Op::Set(byte & 0xF, value)`, or `Op::Set(register: r, value: v)`: the `@contract`s
    /// above the variant have to hold of what it's made with.
    pub(crate) fn check_variant_facts_made(&mut self, made: Id<Expr>) {
        let Some(def) = self.typed.callee(made, self.names) else {
            return;
        };
        let DefKind::Variant { strukt, index } = self.names.def(def).kind else {
            return;
        };
        let facts = self.variant_facts(strukt, index);
        if facts.is_empty() {
            return;
        }
        let variant = &self.ast.structs[strukt].variants()[index];
        let names: Vec<Box<str>> = variant.fields.iter().map(|f| f.name.name.clone()).collect();
        let values: Vec<Option<Id<Expr>>> = match &self.ast.exprs[made] {
            Expr::Call { args, .. } => args.iter().map(|&a| Some(a)).collect(),
            Expr::Construct { fields, .. } => (names.iter())
                .map(|name| (fields.iter()).find(|(f, _)| f.name == *name).map(|&(_, v)| v))
                .collect(),
            _ => return,
        };
        let mark = self.facts.mark();
        // Each field at a place of its own, the variant's, known to be what it's made with.
        let fields: Vec<Value<Place>> = (names.iter().zip(&values))
            .map(|(name, value)| {
                let place = Value::place(Place::Path {
                    root: def,
                    path: vec![name.clone()],
                });
                if let Some(value) = value {
                    self.learn_field(place.clone(), *value);
                }
                place
            })
            .collect();
        for fact in facts {
            let Some(cond) = self.variant_fact_at(fact, &fields) else {
                continue;
            };
            if !self.facts.holds(&cond) {
                let never = self.facts.refuted(&cond);
                self.broken(fact, self.ast.exprs.span(made).clone(), never, true);
            }
        }
        self.facts.forget_since(mark);
    }

    /// In the arm of a match on `scrutinee` whose pattern is `pattern`: what the `@contract`s
    /// above its variant say of what it binds, `Set(register, value)`'s `register`.
    pub(crate) fn assume_variant_facts(&mut self, scrutinee: Id<Expr>, pattern: Id<Pattern>) {
        let Pattern::Variant { path, fields } = &self.ast.patterns[pattern] else {
            return;
        };
        let mut ty = self.typed.expr(scrutinee);
        while let Ty::Ref { to, .. } = *self.typed.ty(ty) {
            ty = to;
        }
        let Ty::Struct(owner, _) = *self.typed.ty(ty) else {
            return;
        };
        let DefKind::Struct(strukt) = self.names.def(owner).kind else {
            return;
        };
        let Some(variants) = &self.ast.structs[strukt].variants else {
            return;
        };
        let Some(last) = path.segments.last() else {
            return;
        };
        let Some(index) = variants.iter().position(|v| v.name.name == last.name) else {
            return;
        };
        let facts = self.variant_facts(strukt, index);
        if facts.is_empty() {
            return;
        }
        let variant = &variants[index];
        let bound: Vec<Option<Id<Pattern>>> = match fields {
            PatternFields::Unit => vec![None; variant.fields.len()],
            PatternFields::Tuple(patterns) => (0..variant.fields.len())
                .map(|i| patterns.get(i).copied())
                .collect(),
            PatternFields::Named { fields, .. } => (variant.fields.iter())
                .map(|f| (fields.iter()).find(|(n, _)| n.name == f.name.name).map(|&(_, p)| p))
                .collect(),
        };
        // A field bound by name is that variable; any other, a place of its own.
        let fields: Vec<Value<Place>> = (variant.fields.iter().zip(bound))
            .map(|(field, pattern)| {
                let local = pattern
                    .filter(|&p| matches!(self.ast.patterns[p], Pattern::Binding { .. }))
                    .and_then(|p| self.names.pattern(p));
                match local {
                    Some(local) => Value::place(Place::var(local)),
                    None => Value::place(Place::Path {
                        root: owner,
                        path: vec![field.name.name.clone()],
                    }),
                }
            })
            .collect();
        for fact in facts {
            if let Some(cond) = self.variant_fact_at(fact, &fields) {
                self.facts.assume(&cond);
            }
        }
    }
}
