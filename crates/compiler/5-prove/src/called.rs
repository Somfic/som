//! `@contract kernel(i) => i < items.len`: what a parameter that's a function is called with.
//! A closure written for it at a call relies on it. Where the function calls the parameter
//! itself, it's checked; what it's given on to, the GPU say, is trusted to keep it.
//!
//! And what a call gives, wherever it's used: `tile.set(gpu::lane(), v)` of `@contract result
//! < GROUP` on `lane`.

use std::cell::Cell;
use std::collections::HashSet;

use som_ast::{BinOp, Child, Expr, Func, Id, Stmt};
use som_base::message::code;
use som_base::msg;
use som_resolve::{DefId, DefKind};
use som_typeck::Ty;

use crate::calls::{UNFOLLOWED, Written};
use crate::facts::{Cond, Value};
use crate::{Place, ProveError, Prover, Subst, as_is};

/// Names the place standing for what one call gives, after the function's own name.
const CALLED: &str = "@call";

/// Going through what a closure may call, for a barrier: what's been gone through already.
struct Waits {
    barrier: DefId,
    funcs: HashSet<Id<Func>>,
    closures: HashSet<Id<Expr>>,
}

impl Prover<'_> {
    /// At call `call` of `func`, with `receiver` and `args` for its parameters from the
    /// `first`th: what each closure written among them for a parameter with a `@contract
    /// kernel(i) => …` relies on, kept for when its body is gone through.
    pub(crate) fn note_closure_facts(
        &mut self,
        call: Id<Expr>,
        func: Id<Func>,
        first: usize,
        receiver: Option<Id<Expr>>,
        args: &[Id<Expr>],
    ) {
        let facts = self.names.call_facts(func).to_vec();
        if facts.is_empty() {
            return;
        }
        let mut given: Vec<Option<Id<Expr>>> = vec![None; first];
        if first == 1 {
            given[0] = receiver;
        }
        given.extend(self.with_defaults(func, first, args).into_iter().map(Some));
        let mut values = Vec::new();
        for arg in &given {
            let value = arg.and_then(|a| self.value_of(a, &as_is));
            values.push(value.filter(|(_, needs)| self.all_hold(needs)).map(|(v, _)| v));
        }
        let binds = self.effect_binds(func, values, call);
        let params = self.names.params(func).to_vec();
        for (fact, (param, called_with)) in self.ast.funcs[func].calls.iter().zip(facts) {
            let Some(closure) = param.and_then(|p| *given.get(p)?).and_then(|a| self.closure_at(a))
            else {
                continue;
            };
            let closure_params = self.names.closure_params(closure).to_vec();
            if closure_params.len() != called_with.len() || self.may_wait(closure) {
                continue;
            }
            let missing = Cell::new(false);
            let subst = |def: DefId| {
                if let Some(at) = called_with.iter().position(|&d| d == def) {
                    return Some(Value::place(Place::var(closure_params[at])));
                }
                if let Some((_, value)) = binds.iter().find(|(d, _)| *d == def) {
                    return Some(value.clone());
                }
                // An argument not followed: nothing's known of it, so nothing of the fact.
                params.contains(&def).then(|| {
                    missing.set(true);
                    Value::place(Place::Path {
                        root: def,
                        path: vec![UNFOLLOWED.into()],
                    })
                })
            };
            let cond = self.cond(fact.fact.condition, true, &subst);
            if !missing.get() {
                self.closure_facts.entry(closure).or_default().push(cond);
            }
        }
    }

    /// The closure `arg` is written as, `(i) => …` or `&(i) => …`, if it is one.
    fn closure_at(&self, arg: Id<Expr>) -> Option<Id<Expr>> {
        match self.ast.exprs[arg] {
            Expr::Closure { .. } => Some(arg),
            Expr::Borrow { expr, .. } => self.closure_at(expr),
            _ => None,
        }
    }

    /// `kernel(x)`, `callee` being `kernel`'s definition, in the body of a function with
    /// `@contract kernel(i) => i < items.len`: `x < items.len` has to be known here.
    pub(crate) fn check_called_with(&mut self, call: Id<Expr>, callee: DefId, args: &[Id<Expr>]) {
        let DefKind::Param { func, index } = self.names.def(callee).kind else {
            return;
        };
        let facts = self.names.call_facts(func).to_vec();
        for (fact, (param, called_with)) in self.ast.funcs[func].calls.iter().zip(facts) {
            if param != Some(index) || called_with.len() != args.len() {
                continue;
            }
            let mut values = Vec::new();
            let mut needs = Vec::new();
            for (k, &arg) in args.iter().enumerate() {
                match self.value_of(arg, &as_is) {
                    Some((value, n)) => {
                        values.push(value);
                        needs.extend(n);
                    }
                    // Nothing's known of it: a place of its own, which nothing's said of.
                    None => values.push(Value::place(Place::Path {
                        root: called_with[k],
                        path: vec![UNFOLLOWED.into()],
                    })),
                }
            }
            let subst = |d: DefId| {
                let at = called_with.iter().position(|&c| c == d)?;
                Some(values[at].clone())
            };
            let cond = self.cond(fact.fact.condition, true, &subst);
            let all = Cond::All(needs.into_iter().chain([cond]).collect());
            if self.facts.holds(&all) {
                continue;
            }
            let written: Vec<Written> = (called_with.iter().copied())
                .zip(args.iter().map(|&a| self.written_arg(a)))
                .map(|(def, (text, len))| (def, text, len))
                .collect();
            let text = self.condition_text(fact.fact.condition, &written);
            let title = msg!["check it first: ", code(format!("if {text} {{ … }}"))];
            let fix = self.check_fix(&text, title);
            self.out.errors.push(ProveError::CalledWithUnmet {
                callee: fact.callee.name.to_string(),
                condition: text,
                reason: fact.fact.reason.as_deref().map(String::from),
                never: self.facts.refuted(&all),
                span: self.ast.exprs.span(call).clone(),
                declared: self.ast.exprs.span(fact.fact.condition).clone(),
                fix,
            });
        }
    }

    /// Whether `closure` may wait at a `gpu::barrier()`, itself or in what it calls: as a
    /// kernel, it's then run past the items it's given, and what its `@contract kernel(i) =>
    /// …` says of its index doesn't hold.
    fn may_wait(&self, closure: Id<Expr>) -> bool {
        let Some(barrier) = self.names.lang_func(som_lang::LangFunc::Barrier) else {
            return false;
        };
        let mut walk = Waits {
            barrier,
            funcs: HashSet::new(),
            closures: HashSet::new(),
        };
        self.expr_waits(closure, &mut walk, true)
    }

    /// Whether `expr` may reach the barrier. `own` is the closure's own body, where a function
    /// it's given from outside could be anything; a function's parameter is given at the call,
    /// which is gone through where it's written.
    fn expr_waits(&self, expr: Id<Expr>, walk: &mut Waits, own: bool) -> bool {
        let called = match self.ast.exprs[expr] {
            Expr::Call { .. } => self.typed.callee(expr, self.names),
            Expr::MethodCall { .. } | Expr::Field { .. } => self.typed.method(expr),
            Expr::Var(_) => match self.names.expr(expr) {
                // `&helper`: a function given as a value.
                Some(def) if matches!(self.names.def(def).kind, DefKind::Func(_)) => Some(def),
                Some(def) if own && self.is_callable(expr) => {
                    return match self.let_closure(def) {
                        Some(body) => walk.closures.insert(body) && self.expr_waits(body, walk, own),
                        None => true,
                    };
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(def) = called {
            if def == walk.barrier {
                return true;
            }
            if let DefKind::Func(func) = self.names.def(def).kind
                && walk.funcs.insert(func)
                && self.func_waits(func, walk)
            {
                return true;
            }
        }
        let mut waits = false;
        self.ast.exprs[expr].for_each_child(|child| {
            waits = waits || self.child_waits(child, walk, own);
        });
        waits
    }

    fn child_waits(&self, child: Child, walk: &mut Waits, own: bool) -> bool {
        match child {
            Child::Expr(e) => self.expr_waits(e, walk, own),
            Child::Stmt(s) => {
                let mut waits = false;
                self.ast.stmts[s].for_each_child(|child| {
                    waits = waits || self.child_waits(child, walk, own);
                });
                waits
            }
        }
    }

    /// A function's body, or for a trait's method, each implementation's.
    fn func_waits(&self, func: Id<Func>, walk: &mut Waits) -> bool {
        if self.ast.funcs[func].in_trait {
            let implementations: Vec<Id<Func>> = (self.ast.funcs.iter())
                .filter(|&(f, _)| f != func && self.trait_declaration(f) == Some(func))
                .map(|(f, _)| f)
                .collect();
            for f in implementations {
                if walk.funcs.insert(f) && self.func_waits(f, walk) {
                    return true;
                }
            }
        }
        match self.ast.funcs[func].body {
            Some(body) => self.expr_waits(body, walk, false),
            None => false,
        }
    }

    /// Whether `expr`'s value can be called: a function, a closure, or a type parameter's,
    /// which may be either.
    fn is_callable(&self, expr: Id<Expr>) -> bool {
        let ty = self.through_ref(self.typed.expr(expr));
        matches!(
            self.typed.ty(ty),
            Ty::Fn { .. } | Ty::FnItem(..) | Ty::Closure(..) | Ty::Param(_)
        )
    }

    /// The body of the closure variable `def` is made with, written out: `let f = (x) => …`.
    fn let_closure(&self, def: DefId) -> Option<Id<Expr>> {
        let DefKind::Local(stmt) = self.names.def(def).kind else {
            return None;
        };
        let Stmt::Let { value, .. } = self.ast.stmts[stmt] else {
            return None;
        };
        match self.ast.exprs[value] {
            Expr::Closure { body, .. } => Some(body),
            _ => None,
        }
    }

    /// What call `expr` gives, as a place of its own, with what its function's `@contract`s
    /// say of it known: `gpu::lane()` is below `GROUP` wherever it's used.
    pub(crate) fn call_result(&mut self, expr: Id<Expr>, subst: Subst) -> Option<Value<Place>> {
        let (func, given) = match &self.ast.exprs[expr] {
            Expr::Call { args, .. } => (self.callee(expr)?, (None, args.clone())),
            Expr::MethodCall { receiver, args, .. } => {
                (self.method(expr)?, (Some(*receiver), args.clone()))
            }
            _ => return None,
        };
        let result = self.names.result_of(func)?;
        let (receiver, args) = given;
        let args = self.with_defaults(func, usize::from(receiver.is_some()), &args);
        let mut values = Vec::new();
        for arg in receiver.into_iter().chain(args) {
            let value = self.value_of(arg, subst);
            values.push(value.filter(|(_, needs)| self.all_hold(needs)).map(|(v, _)| v));
        }
        // One for each call, and for each set of arguments it's read with: a `@require`'s call
        // reads its parameters as each caller's arguments.
        let place = Place::Path {
            root: self.names.func(func),
            path: vec![format!("{CALLED} {expr:?} {values:?}").into()],
        };
        let mut binds = self.effect_binds(func, values, expr);
        binds.push((result, Value::place(place.clone())));
        let params = self.names.params(func).to_vec();
        // Each part of an `&&` on its own: `result <= self && result <= other` still says what it
        // is at most of the one that is followed, where the other is not.
        let mut clauses = Vec::new();
        let mut parts: Vec<Id<Expr>> = (self.ast.funcs[func].ensures.iter()).map(|clause| clause.condition).collect();
        while let Some(part) = parts.pop() {
            match self.ast.exprs[part] {
                Expr::Binary { op: BinOp::And, lhs, rhs } => parts.extend([rhs, lhs]),
                _ => clauses.push(part),
            }
        }
        for condition in clauses {
            let missing = Cell::new(false);
            let subst = |d: DefId| {
                if let Some((_, value)) = binds.iter().find(|(b, _)| *b == d) {
                    return Some(value.clone());
                }
                params.contains(&d).then(|| {
                    missing.set(true);
                    Value::place(Place::Path {
                        root: d,
                        path: vec![UNFOLLOWED.into()],
                    })
                })
            };
            let cond = self.cond(condition, true, &subst);
            if !missing.get() {
                self.facts.assume(&cond);
            }
        }
        Some(Value::place(place))
    }
}
