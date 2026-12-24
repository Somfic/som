//! Functions' `@require`s: known to hold at each call, and relied on in their bodies.

use std::cell::RefCell;

use som_ast::{Expr, Func, Id, Where};
use som_base::message::code;
use som_base::msg;
use som_resolve::DefId;
use som_typeck::{Ty, TypeId, Unproven};

use crate::facts::{Compare, Cond, Term, Value};
use crate::{Place, ProveError, Prover, as_is};

/// Stands for an argument that isn't followed, so what's said of it is never known.
pub(crate) const UNFOLLOWED: &str = "?";

/// A `@require` not known to hold at a call: the condition, how it reads there, and what
/// it means.
pub(crate) struct Unmet {
    condition: Id<Expr>,
    text: String,
    reason: Option<String>,
    /// It's known not to hold.
    never: bool,
}

/// A parameter, its argument as written, and that argument's length where it's an array
/// written out.
pub(crate) type Written = (DefId, String, Option<i128>);

impl Prover<'_> {
    /// Function `func`'s own `@require`s: none on a trait's method in an implementation, and
    /// each one that can be followed.
    pub(crate) fn check_wheres(&mut self, id: Id<Func>) {
        let ast = self.ast;
        let func = &ast.funcs[id];
        // A trait's method has the trait's conditions, all a caller through the trait knows.
        if let (Some(clause), Some(declared)) = (func.requires.first(), self.trait_declaration(id))
        {
            let trait_ = (ast.traits.iter())
                .find(|(_, t)| t.methods.contains(&declared))
                .map(|(_, t)| t.name.name.to_string())
                .unwrap_or_default();
            self.out.errors.push(ProveError::WhereOnImpl {
                method: func.name.name.to_string(),
                trait_,
                span: ast.exprs.span(clause.condition).clone(),
            });
        }
        for clause in &func.requires {
            if self.cond(clause.condition, true, &as_is).has_unknown() {
                self.out.errors.push(ProveError::UnfollowedWhere {
                    span: ast.exprs.span(clause.condition).clone(),
                });
            }
        }
    }

    /// A call `call` of `func`: each of its `@require`s has to be known to hold.
    pub(crate) fn check_call(
        &mut self,
        call: Id<Expr>,
        func: Id<Func>,
        first: usize,
        receiver: Option<Id<Expr>>,
        args: &[Id<Expr>],
    ) {
        let unmet = self.unproven(call, func, first, receiver, args);
        if self.checks_unmet(call, &unmet) {
            return;
        }
        for unmet in unmet {
            let title = msg![
                "check it first: ",
                code(format!("if {} {{ … }}", unmet.text))
            ];
            let fix = self.check_fix(&unmet.text, title);
            self.out.errors.push(ProveError::Unproven {
                func: self.ast.funcs[func].name.name.to_string(),
                condition: unmet.text,
                reason: unmet.reason,
                never: unmet.never,
                span: self.ast.exprs.span(call).clone(),
                declared: self.ast.exprs.span(unmet.condition).clone(),
                fix,
            });
        }
    }

    /// In a `@draft`, has `unmet` checked before `call` as the program runs, and says so: not where one never
    /// holds, nor where one says something of `each` element, which nothing runs.
    pub(crate) fn checks_unmet(&mut self, call: Id<Expr>, unmet: &[Unmet]) -> bool {
        if !self.drafting() || unmet.iter().any(|u| u.never || !som_ast::runs(self.ast, u.condition)) {
            return false;
        }
        if !unmet.is_empty() {
            let mut checked = Unproven::default();
            checked.requires.insert(call, unmet.iter().map(|u| u.condition).collect());
            self.leave_unproven(|u| u.extend(checked));
        }
        true
    }

    /// `args`, given for `func`'s parameters from the `first`th, then the defaults of those left
    /// out, as their values are written.
    pub(crate) fn with_defaults(&self, func: Id<Func>, first: usize, args: &[Id<Expr>]) -> Vec<Id<Expr>> {
        let left_out = first + args.len()..self.ast.funcs[func].params.len();
        let defaults = left_out.map_while(|index| {
            self.ast.funcs[self.names.param_default(self.ast, func, index)?].body
        });
        args.iter().copied().chain(defaults).collect()
    }

    /// The `@require`s of `func` not known to hold at a call of it, with `receiver` and `args`
    /// for its parameters from the `first`th; each with how it reads there.
    pub(crate) fn unproven(
        &mut self,
        call: Id<Expr>,
        func: Id<Func>,
        first: usize,
        receiver: Option<Id<Expr>>,
        args: &[Id<Expr>],
    ) -> Vec<Unmet> {
        let mut given: Vec<Option<Id<Expr>>> = vec![None; first];
        if first == 1 {
            given[0] = receiver;
        }
        given.extend(self.with_defaults(func, first, args).into_iter().map(Some));
        // `pair.swap(0, 1)` of a `[i32; 2]`: read through the callee's `self.len`, its
        // length is what its type says.
        for &arg in given.iter().flatten() {
            self.assume_array_len(arg);
        }
        let mut values = Vec::new();
        // What each value is only so with: `held - 1`, that `held` isn't 0.
        let mut needs = Vec::new();
        for arg in &given {
            let (value, needed) = arg.and_then(|a| self.value_of(a, &as_is)).unzip();
            values.push(value);
            needs.push(needed.unwrap_or_default());
        }
        // `N` of `first<N>`, at this call: 3, or the caller's own `M`.
        let mut generics: Vec<(DefId, Value<Place>)> = (self.names.type_params(func).iter())
            .zip(self.typed.type_args(call))
            .filter_map(|(&param, &arg)| Some((param, self.generic_value(arg)?)))
            .collect();
        // `N` of `impl<T, N: usize> Synced<T, N>`, called on a `Synced<i32, 2048>`: 2048.
        if first == 1
            && let Some(receiver) = receiver
        {
            generics.extend(self.receiver_generics(func, receiver));
        }
        let mut failed = Vec::new();
        for (clause, declared) in self.requires_of(func) {
            let condition = clause.condition;
            let params = self.names.params(declared).to_vec();
            // First with what each argument is, then with each worked out of others, `i - j`
            // or `hi / 2`, as only what it's at most and least: `i - j < a.len` is no
            // comparison of two places, but `i - j` is at most `i`.
            let worked_out: Vec<bool> = (given.iter())
                .map(|arg| arg.is_some_and(|a| matches!(self.ast.exprs[a], Expr::Binary { .. })))
                .collect();
            let tries = if worked_out.iter().any(|&w| w) { 2 } else { 1 };
            let (mut holds, mut never) = (false, false);
            for attempt in 0..tries {
                let values_now: Vec<Option<Value<Place>>> = (values.iter().enumerate())
                    .map(|(i, v)| if attempt == 1 && worked_out[i] { None } else { v.clone() })
                    .collect();
                // The arguments the condition reads: what the others need is no part of it.
                let read = RefCell::new(vec![false; given.len()]);
                let subst = |def: DefId| -> Option<Value<Place>> {
                    if let Some((_, value)) = generics.iter().find(|(p, _)| *p == def) {
                        return Some(value.clone());
                    }
                    let index = params.iter().position(|&d| d == def)?;
                    if let Some(read) = read.borrow_mut().get_mut(index) {
                        *read = true;
                    }
                    let unfollowed = || {
                        Value::place(Place::Path {
                            root: def,
                            path: vec![UNFOLLOWED.into()],
                        })
                    };
                    Some(
                        values_now
                            .get(index)
                            .cloned()
                            .flatten()
                            .unwrap_or_else(unfollowed),
                    )
                };
                // A trait's `@require` reads the callee's implementation's properties.
                let caller_block = std::mem::replace(&mut self.impl_block, self.names.impl_of(func));
                let receiver_ty = receiver.and_then(|r| self.expr_ty(r));
                let caller_receiver = std::mem::replace(&mut self.receiver_ty, receiver_ty);
                let cond = self.cond(condition, true, &subst);
                self.impl_block = caller_block;
                self.receiver_ty = caller_receiver;
                let read = read.into_inner();
                let needed = (needs.iter().enumerate())
                    .filter(|&(i, _)| read[i] && values_now[i].is_some())
                    .flat_map(|(_, needs)| needs.iter().cloned());
                let all = Cond::All(needed.chain([cond]).collect());
                // `get(i % 8)`: no sum of places, but from 0 to 7, which may be enough.
                let mark = self.facts.mark();
                for (index, arg) in given.iter().enumerate() {
                    if values_now.get(index).is_some_and(Option::is_some) {
                        continue;
                    }
                    let (Some(arg), Some(&param)) = (*arg, params.get(index)) else {
                        continue;
                    };
                    let at = Value::place(Place::Path {
                        root: param,
                        path: vec![UNFOLLOWED.into()],
                    });
                    // `&[1, 2, 3]` given for a slice: its length is in its type.
                    if let Some(len) = self.array_len(arg).filter(Value::is_number) {
                        let at_len = Value::place(Place::Path {
                            root: param,
                            path: vec![UNFOLLOWED.into(), som_lang::LEN.into()],
                        });
                        self.facts.assume(&Cond::compare(&at_len, Compare::Equal, &len));
                    }
                    if let Some((least, most)) = self.range_of(arg) {
                        self.facts.assume(&Cond::compare(&at, Compare::GreaterOrEqual, &Value::number(least)));
                        self.facts.assume(&Cond::compare(&at, Compare::LessOrEqual, &Value::number(most)));
                    }
                    // `(lo + hi) / 2`: at most `hi - 1` where `lo < hi`.
                    for most in self.upper_bounds(arg) {
                        self.facts.assume(&Cond::compare(&at, Compare::LessOrEqual, &most));
                    }
                    for least in self.lower_bounds(arg) {
                        self.facts.assume(&Cond::compare(&at, Compare::GreaterOrEqual, &least));
                    }
                }
                holds = self.facts.holds(&all);
                // False, with what's known of the arguments: `2 + 3 <= 4`.
                never = never || (!holds && self.facts.refuted(&all));
                self.facts.forget_since(mark);
                if holds {
                    break;
                }
            }
            if holds {
                continue;
            }
            let written = self.written_args(&params, &given, &generics);
            failed.push(Unmet {
                condition,
                text: self.condition_text(condition, &written),
                reason: clause.reason.as_deref().map(String::from),
                never,
            });
        }
        failed
    }

    /// How each parameter reads at a call: the argument as written, or for `N`, the caller's
    /// own `M`.
    fn written_args(
        &self,
        params: &[DefId],
        given: &[Option<Id<Expr>>],
        generics: &[(DefId, Value<Place>)],
    ) -> Vec<Written> {
        let args = (params.iter().copied())
            .zip(given)
            .filter_map(|(def, arg)| {
                let (text, len) = self.written_arg((*arg)?);
                Some((def, text, len))
            });
        let own = generics
            .iter()
            .filter_map(|(param, value)| match &value.term {
                Term::Place(Place::Len(own)) if value.offset == 0 => {
                    Some((*param, self.names.def(*own).name.to_string(), None))
                }
                _ => None,
            });
        args.chain(own).collect()
    }

    /// An argument as written, and its length where it's an array written out: `&[1, 2]`'s
    /// `.len` reads as `2`.
    pub(crate) fn written_arg(&self, arg: Id<Expr>) -> (String, Option<i128>) {
        let mut inner = arg;
        while let Expr::Borrow { expr, .. } = self.ast.exprs[inner] {
            inner = expr;
        }
        let len = match &self.ast.exprs[inner] {
            Expr::Array(values) => Some(values.len() as i128),
            _ => None,
        };
        (self.ast.exprs.span(arg).get_text().to_string(), len)
    }

    /// That `.len` of what `arg` is, a `[T; N]`, is `N`.
    fn assume_array_len(&mut self, arg: Id<Expr>) {
        let Some(len) = self.array_len(arg) else {
            return;
        };
        let Some((root, mut path)) = self
            .value_of(arg, &as_is)
            .and_then(|(base, _)| base.into_path())
        else {
            return;
        };
        path.push(som_lang::LEN.into());
        let place = Value::place(Place::Path { root, path });
        self.facts
            .assume(&Cond::compare(&place, Compare::Equal, &len));
    }

    /// What a generic value argument is to the prover: a number, or a value parameter of the
    /// function it's in.
    /// What the parameters of method `func`'s `self` type stand for, called on `receiver`:
    /// each value parameter of its impl, by where it is in the type.
    fn receiver_generics(&mut self, func: Id<Func>, receiver: Id<Expr>) -> Vec<(DefId, Value<Place>)> {
        let Some(&this) = self.names.params(func).first() else {
            return Vec::new();
        };
        let declared = self.through_ref(self.typed.local(this));
        let Some(given) = self.expr_ty(receiver).map(|t| self.through_ref(t)) else {
            return Vec::new();
        };
        let (Ty::Struct(_, params), Ty::Struct(_, args)) =
            (self.typed.ty(declared).clone(), self.typed.ty(given).clone())
        else {
            return Vec::new();
        };
        (params.iter().zip(&args))
            .filter_map(|(&param, &arg)| match *self.typed.ty(param) {
                Ty::Param(def) => Some((def, self.generic_value(arg)?)),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn generic_value(&mut self, arg: TypeId) -> Option<Value<Place>> {
        match *self.typed.ty(arg) {
            Ty::Value(som_typeck::Value::Int(n)) => Some(Value::number(n as i128)),
            Ty::Param(def) => Some(match self.bound.get(&def) {
                Some(&n) => Value::number(n),
                None => {
                    self.facts.unsigned(Place::Len(def));
                    Value::place(Place::Len(def))
                }
            }),
            _ => None,
        }
    }

    /// Function `func`'s `@require`s, each with the function whose parameters it names: its
    /// own, or for a trait's method in an implementation, the trait's.
    fn requires_of(&self, func: Id<Func>) -> Vec<(Where, Id<Func>)> {
        let declared = self.trait_declaration(func).unwrap_or(func);
        (self.ast.funcs[declared].requires.iter())
            .map(|c| (c.clone(), declared))
            .collect()
    }

    /// For a method implementing a trait's: the trait's, from it or a trait it builds on.
    pub(crate) fn trait_declaration(&self, func: Id<Func>) -> Option<Id<Func>> {
        Some(self.names.trait_declaration(self.ast, func)?.1)
    }

    /// Learns function `func`'s `@require`s, which its body relies on.
    pub(crate) fn assume_requires(&mut self, func: Id<Func>) {
        self.assume_invariants(func);
        let own = self.names.params(func).to_vec();
        for (clause, declared) in self.requires_of(func) {
            let theirs = self.names.params(declared).to_vec();
            let subst = |def: DefId| {
                let index = theirs.iter().position(|&d| d == def)?;
                Some(Value::place(Place::var(*own.get(index)?)))
            };
            let cond = self.cond(clause.condition, true, &subst);
            self.facts.assume(&cond);
        }
    }

    /// Condition `expr` as it reads with each parameter in `written` replaced by its
    /// argument: `i < self.len` at `xs.at(k)` is `k < xs.len`.
    pub(crate) fn condition_text(&self, expr: Id<Expr>, written: &[Written]) -> String {
        let text = |e: Id<Expr>| self.condition_text(e, written);
        match &self.ast.exprs[expr] {
            Expr::Int(n) => n.to_string(),
            Expr::Bool(b) => b.to_string(),
            Expr::Var(path) => {
                let arg =
                    (self.names.expr(expr)).and_then(|def| written.iter().find(|(d, ..)| *d == def));
                match arg {
                    // `.write(…)`: called on `self`.
                    Some((_, arg, _)) if arg == "." => som_lang::SELF_VALUE.to_string(),
                    Some((_, arg, _))
                        if arg.chars().all(|c| c.is_alphanumeric() || "_.".contains(c)) =>
                    {
                        arg.clone()
                    }
                    Some((_, arg, _)) => format!("({arg})"),
                    None => path.to_string(),
                }
            }
            // `a.len` of `&[1, 2, 3]` given for `a`: 3.
            Expr::Field { object, field }
                if &*field.name == som_lang::LEN
                    && let Some(def) = self.names.expr(*object)
                    && let Some((.., Some(len))) = written.iter().find(|(d, ..)| *d == def) =>
            {
                len.to_string()
            }
            Expr::Field { object, field } => {
                let on_self = (self.names.expr(*object))
                    .is_some_and(|def| written.iter().any(|(d, arg, _)| *d == def && arg == "."));
                match on_self {
                    true => format!(".{}", field.name),
                    false => format!("{}.{}", text(*object), field.name),
                }
            }
            Expr::Deref(inner) => text(*inner),
            Expr::Not(inner) => format!("!{}", text(*inner)),
            Expr::Binary { op, lhs, rhs } => {
                format!("{} {} {}", text(*lhs), op.symbol(), text(*rhs))
            }
            _ => self.ast.exprs.span(expr).get_text().to_string(),
        }
    }
}
