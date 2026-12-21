use som_ast::{Expr, Id};
use som_lang::LangTrait;
use som_resolve::{DefId, DefKind};

use super::Checker;
use crate::impls::{self};
use crate::ty::{Ty, TypeId};
use crate::unify::VarKind;

impl Checker<'_> {
    /// Notes `expr` if it's a `From::from` call whose argument alone becomes `expected`,
    /// decided before it: `string::from("a")` where a `string` is expected, the literal being
    /// one there, or `List::from([1, 2])`, converted there by the one `From` there is.
    pub(super) fn note_needless_from(&mut self, expr: Id<Expr>, expected: TypeId) {
        let Expr::Call { args, .. } = &self.ast.exprs[expr] else {
            return;
        };
        let (&[arg], Some(from)) = (&args[..], self.names.lang(LangTrait::From)) else {
            return;
        };
        let def = (self.records.callees.get(&expr).copied()).or_else(|| self.names.expr(expr));
        let Some(DefKind::Func(func)) = def.map(|d| &self.names.def(d).kind) else {
            return;
        };
        let func = *func;
        let of_from = match self.names.impl_of(func) {
            Some(i) => self.impls[i].trait_ == Some(from),
            None => self.trait_of(func) == Some(from),
        };
        let (Some(found), Some(given)) = (self.exprs[expr], self.exprs[arg]) else {
            return;
        };
        let expected = self.u.shallow(expected);
        if !of_from || self.u.shallow(found) != expected {
            return;
        }
        let needless = match (&self.ast.exprs[arg], self.u.get(expected)) {
            (Expr::Str(_), ty) => *ty == Ty::CStr || expected == self.u.table.text,
            (Expr::Int(_), ty) => matches!(ty, Ty::Int(_) | Ty::Float(_)),
            (Expr::Float(_), ty) => matches!(ty, Ty::Float(_)),
            (Expr::Char(_) | Expr::Bool(_), _) => false,
            _ => self.could_convert(expected, given),
        };
        if needless {
            self.records.needless_froms.insert(expr);
        }
    }

    /// Whether `expr`, of type `found`, becomes the struct `expected` through its `From`
    /// implementation: `let list: List<i32> = [1, 2, 3]` is `List::from([1, 2, 3])`. Records it
    /// if so. Only one step, only into a struct that's known, and only when exactly one
    /// implementation could take `found`; the struct's type arguments can follow from it.
    pub(super) fn from_conversion(
        &mut self,
        expr: Id<Expr>,
        expected: TypeId,
        found: TypeId,
    ) -> bool {
        let Some((from, source, fitting)) = self.from_impls(expected, found) else {
            return false;
        };
        let [(target, arg, ref bounded)] = fitting[..] else {
            return false;
        };
        for &(param, fresh) in bounded {
            for &bound in self.names.bounds(param) {
                self.deferred
                    .obligations
                    .push((fresh, bound, Vec::new(), self.span(expr), None));
            }
        }
        let (expected, shallow) = (self.u.shallow(expected), self.u.shallow(found));
        if self.u.unify(target, expected).is_err() || self.u.unify(arg, source).is_err() {
            return false;
        }
        if source != shallow {
            let _ = self.u.unify(shallow, source);
        }
        let Some(func) =
            self.trait_method(from, LangTrait::From.method().expect("From has a method"))
        else {
            return false;
        };
        self.conversions
            .insert(expr, (self.names.func(func), vec![expected, source]));
        true
    }

    /// Whether `expr`, an iterator, is collected into `expected`, which implements `Collect`
    /// of what it gives: `let evens: List<i32> = numbers.where(…)` is
    /// `numbers.where(…).collect()`. Records it if so. Only into a type that's known.
    pub(super) fn collect_conversion(
        &mut self,
        expr: Id<Expr>,
        expected: TypeId,
        found: TypeId,
    ) -> bool {
        let (Some(iterator), Some(collect), Some(collect_into)) = (
            self.names.lang(LangTrait::Iterator),
            self.names.lang(LangTrait::Collect),
            self.names.lang_func(som_lang::LangFunc::CollectInto),
        ) else {
            return false;
        };
        self.infer_from_called();
        let (expected, found) = (self.u.shallow(expected), self.u.shallow(found));
        let unknown = |ty: &Ty| matches!(ty, Ty::Var(_) | Ty::Error | Ty::Param(_));
        if unknown(self.u.get(expected))
            || unknown(self.u.get(found))
            || !self.implements(found, iterator)
        {
            return false;
        }
        let Some(index) = self.assoc_index(iterator, "Item") else {
            return false;
        };
        let assoc = self.u.intern(Ty::Assoc {
            base: found,
            trait_: iterator,
            index,
        });
        let item = self.normalize_assoc(assoc);
        let Some(target) = self.collected_into(collect, expected, item) else {
            return false;
        };
        if self.u.unify(expected, target).is_err() {
            return false;
        }
        self.conversions
            .insert(expr, (collect_into, vec![found, expected]));
        true
    }

    /// What `expected`, maybe with parts not known yet (`List` for `List<_>`), is when it
    /// collects `item`s: the type of the `Collect` implementation that takes them, its own
    /// bounds met. Of several, one holding values beats one holding references: `&i32`s are
    /// collected into a `List<i32>` by copying, not a `List<&i32>`. `None` if none fits, or
    /// it isn't clear which.
    fn collected_into(&mut self, collect: DefId, expected: TypeId, item: TypeId) -> Option<TypeId> {
        let mut fitting = Vec::new();
        for index in self.impls.ids() {
            let info = self.impls[index].clone();
            let (true, Some(target), Some(&arg)) = (
                info.trait_ == Some(collect),
                info.target,
                info.trait_args.first(),
            ) else {
                continue;
            };
            let mut bound = vec![None; info.params.len()];
            let u = &self.u;
            if !impls::match_type(&u.table, arg, item, &info.params, &mut bound, &|t| {
                u.shallow(t)
            }) {
                continue;
            }
            // Those the item doesn't say are worked out from what's expected.
            let subst: Vec<(DefId, TypeId)> = (info.params.iter().copied().zip(bound))
                .map(|(p, b)| (p, b.unwrap_or_else(|| self.u.fresh(VarKind::Any))))
                .collect();
            let target = impls::substitute(&mut self.u.table, target, &subst);
            if !self.u.could_fit(target, expected) {
                continue;
            }
            let meets = subst.iter().all(|&(param, ty)| {
                let known = !matches!(self.u.shallow_ty(ty), Ty::Var(_));
                !known || (self.names.bounds(param).iter()).all(|&b| self.implements(ty, b))
            });
            if meets {
                fitting.push(target);
            }
        }
        let references = |c: &Self, ty: TypeId| {
            let (mut count, mut stack) = (0, vec![ty]);
            while let Some(ty) = stack.pop() {
                let ty = c.u.shallow(ty);
                count += usize::from(matches!(c.u.get(ty), Ty::Ref { .. }));
                stack.extend(c.u.get(ty).children());
            }
            count
        };
        let fewest = fitting.iter().map(|&t| references(self, t)).min()?;
        fitting.retain(|&t| references(self, t) == fewest);
        match fitting[..] {
            [target] => Some(target),
            _ => None,
        }
    }

    /// Whether `param` takes `found` with the number inside it, if one's not decided yet,
    /// as the `i32` or `f64` it would be anyway: `&i32` for a `&` of an undecided integer.
    pub(super) fn fits_as_default(&self, param: TypeId, found: TypeId) -> bool {
        let (mut param, mut found) = (self.u.shallow(param), self.u.shallow(found));
        loop {
            match (self.u.get(param), self.u.get(found)) {
                (&Ty::Ref { to: p, .. }, &Ty::Ref { to: f, .. })
                | (&Ty::Optional(p), &Ty::Optional(f)) => {
                    (param, found) = (self.u.shallow(p), self.u.shallow(f));
                }
                _ => break,
            }
        }
        match self.u.var_kind(found) {
            Some(VarKind::Int | VarKind::Integer) => self.u.could_fit(param, self.u.table.i32),
            Some(VarKind::Float) => self.u.could_fit(param, self.u.table.f32),
            _ => true,
        }
    }

    /// Whether a `found` with something in it not known yet, `&_?`, fits more than one of
    /// the `From` implementations making the struct `expected`: which one depends on what
    /// isn't known, and that it isn't is the error, reported where it's made.
    pub(super) fn conversion_undecided(&mut self, expected: TypeId, found: TypeId) -> bool {
        let unknown = |c: &Self, ty: TypeId| {
            let mut stack = vec![ty];
            while let Some(ty) = stack.pop() {
                let ty = c.u.shallow(ty);
                if c.u.var_kind(ty) == Some(VarKind::Any) {
                    return true;
                }
                stack.extend(c.u.get(ty).children());
            }
            false
        };
        unknown(self, found)
            && self
                .from_impls(expected, found)
                .is_some_and(|(.., fitting)| fitting.len() > 1)
    }

    /// Like `from_conversion`, without changing anything: for choosing between functions with
    /// the same name.
    pub(super) fn could_convert(&mut self, expected: TypeId, found: TypeId) -> bool {
        self.from_impls(expected, found)
            .is_some_and(|(.., fitting)| fitting.len() == 1)
    }

    /// The `From` implementations that could make `found` into struct `expected`, each with
    /// its parameters fresh; also the trait, and what `found` counts as (a collection literal
    /// as an array). `None` if `expected` isn't a struct or `found` isn't known well enough.
    fn from_impls(
        &mut self,
        expected: TypeId,
        found: TypeId,
    ) -> Option<(DefId, TypeId, Vec<(TypeId, TypeId, Vec<(DefId, TypeId)>)>)> {
        let from = self.names.lang(LangTrait::From)?;
        let expected = self.u.shallow(expected);
        if matches!(self.u.get(expected), Ty::Var(_) | Ty::Error) {
            return None;
        }
        let shallow = self.u.shallow(found);
        // A collection literal is an array, unless something says otherwise.
        let source = match (self.u.get(shallow), self.u.var_kind(shallow)) {
            (Ty::Error, _) => return None,
            (_, Some(VarKind::Collection { element, len })) => {
                self.u.intern(Ty::Array { element, len })
            }
            (_, Some(VarKind::Any)) => return None,
            _ => shallow,
        };
        let mut fitting = Vec::new();
        for index in self.impls.ids() {
            let info = &self.impls[index];
            if info.trait_ != Some(from) {
                continue;
            }
            let (Some(target), Some(&arg)) = (info.target, info.trait_args.first()) else {
                continue;
            };
            let subst = self.fresh_subst(&info.params.clone());
            let target = impls::substitute(&mut self.u.table, target, &subst);
            let arg = impls::substitute(&mut self.u.table, arg, &subst);
            if self.u.could_fit(target, expected) && self.u.could_fit(arg, source) {
                fitting.push((target, arg, subst));
            }
        }
        // A value fits where its optional is expected too: `5` fits `From<i32?>`. The one
        // taking it as it is goes first.
        if fitting.len() > 1 && !matches!(self.u.get(shallow), Ty::Optional(_)) {
            let exact: Vec<_> = (fitting.iter())
                .filter(|&&(_, arg, _)| !matches!(self.u.shallow_ty(arg), Ty::Optional(_)))
                .cloned()
                .collect();
            if !exact.is_empty() {
                fitting = exact;
            }
        }
        // A number nothing's decided yet, maybe behind a `&` or in an optional, fits each
        // number type's: it's the one it would be anyway, an `i32` or `f64`. `println(5)` is
        // `println(string::from(5 as i32))`.
        if fitting.len() > 1 {
            fitting.retain(|&(_, arg, _)| self.fits_as_default(arg, shallow));
        }
        Some((from, source, fitting))
    }
}
