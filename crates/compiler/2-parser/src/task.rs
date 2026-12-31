//! `@task build(id, ground)`, a call done beside the program: read as the one it stands for,
//! `som::task::run((id, ground), given => build(given[0], given[1]))`. What it's given is worked
//! out here and moved into the task, and so is what a method is called on.
//!
//! `@task fn build(id: i32) -> Mesh { … }`, a function each call of which is one: read as
//! `fn build(id: i32) -> Task<Mesh> = som::task::run(id, given => { let id = given; … })`.

use som_base::advice;
use som_ast::{Expr, Id, Ident, Param, Path, Span, Stmt, TypeExpr};
use som_base::message::code;
use som_base::msg;
use som_lang::Builtin;

use crate::Parser;
use crate::expr::closure_param;
use crate::grammar::Bp;
use crate::tuple::MAX_TUPLE;

/// What the task is given, in a variable no code can name.
const GIVEN: &str = " given";

impl Parser<'_> {
    pub(crate) fn parse_task(&mut self, start: &Span) -> Option<Id<Expr>> {
        self.advance();
        let call = self.parse_expr_bp(Bp::PREFIX)?;
        let span = self.span_from(start);
        let given = match &self.ast.exprs[call] {
            Expr::Hole => return Some(call),
            Expr::Call { args, .. } => args.clone(),
            Expr::MethodCall { receiver, args, .. } => [&[*receiver], &args[..]].concat(),
            _ => {
                self.error_at(
                    self.ast.exprs.span(call).clone(),
                    msg!["a ", code(Builtin::Task.name()), " is a call"],
                    msg![
                        "a function to do beside the program, and what to give it: ",
                        code("@task build(3)")
                    ],
                );
                return Some(call);
            }
        };
        if self.too_many_given(given.len(), &span) {
            return Some(call);
        }

        let spans: Vec<Span> = (given.iter())
            .map(|&value| self.ast.exprs.span(value).clone())
            .collect();
        let taken: Vec<Id<Expr>> = (spans.iter().enumerate())
            .map(|(at, span)| self.given_at(at, given.len(), span))
            .collect();
        let mut inner = self.ast.exprs[call].clone();
        match &mut inner {
            Expr::MethodCall { receiver, args, .. } => {
                *receiver = taken[0];
                *args = taken[1..].to_vec();
            }
            Expr::Call { args, .. } => *args = taken,
            _ => unreachable!("anything else was reported"),
        }
        let at = self.ast.exprs.span(call).clone();
        let body = self.ast.exprs.alloc(inner, at);
        let work = Expr::Closure {
            params: vec![closure_param(hidden(&span), None)],
            body,
        };
        let work = self.ast.exprs.alloc(work, span.clone());
        let given = self.all_given(given, &span);
        let run = self.std_call("task", "run", vec![given, work], &span);
        // The call's node becomes the whole, so no unreferenced one is left behind.
        self.ast.exprs.replace(call, run, span);
        Some(call)
    }

    /// A `@task` function gives a `Task`, which only what does the work knows how to make.
    pub(crate) fn check_task_function(&mut self, task: &Span, prop: bool, more_said: bool) {
        let name = code(Builtin::Task.name());
        let (title, hint) = if prop {
            (
                msg!["a property can't be a ", name],
                msg!["reading one starts nothing: make it a ", code("fn")],
            )
        } else if more_said {
            (
                msg![name.clone(), " goes alone above a function"],
                msg!["say the rest of a function of its own, and call that with ", name],
            )
        } else {
            return;
        };
        self.error_at(task.clone(), title, hint);
    }

    /// Makes the function `name` one that starts a task, which does its body, and gives that.
    pub(crate) fn make_task(
        &mut self,
        name: &Ident,
        params: &mut [Param],
        returns: &mut Option<Id<TypeExpr>>,
        body: &mut Option<Id<Expr>>,
    ) {
        let span = &name.span;
        // `= x * 2` with no type written: it's worked out, from the call this makes it.
        let inferred = returns.is_none()
            && body.is_some_and(|body| !matches!(self.ast.exprs[body], Expr::Block { .. }));
        let mut types = Vec::new();
        if !inferred {
            let made = returns.map_or(span, |ty| self.ast.types.span(ty)).clone();
            let gives =
                returns.unwrap_or_else(|| self.ast.types.alloc(TypeExpr::Unit, made.clone()));
            // Said of the call too, so a body that gives something else is reported where it does.
            let given = self.ast.types.alloc(TypeExpr::Infer, made.clone());
            let copy = self.ast.types[gives].clone();
            types = vec![given, self.ast.types.alloc(copy, made.clone())];
            let task = TypeExpr::Named {
                path: self.std_path("task", "Task", &made),
                args: vec![gives],
            };
            *returns = Some(self.ast.types.alloc(task, made));
        }
        let Some(work) = *body else { return };
        if self.too_many_given(params.len(), span) {
            return;
        }

        let count = params.len();
        let mut given = Vec::new();
        let mut stmts = Vec::new();
        for (at, param) in params.iter_mut().enumerate() {
            let at_param = param.name.span.clone();
            let path = Path {
                segments: vec![param.name.clone()],
                written: None,
            };
            // `&self` whole, whose type is all of it, and not only its name.
            let written = match param.ty {
                Some(ty) if &*param.name.name == som_lang::SELF_VALUE => {
                    self.ast.types.span(ty).clone()
                }
                _ => at_param.clone(),
            };
            given.push(self.ast.exprs.alloc(Expr::Var(path), written));
            let taken = Stmt::Let {
                name: param.name.clone(),
                mutable: std::mem::take(&mut param.mutable),
                ty: None,
                value: self.given_at(at, count, &at_param),
            };
            stmts.push(self.ast.stmts.alloc(taken, at_param));
        }
        let at_work = self.ast.exprs.span(work).clone();
        let whole = Expr::Block {
            stmts,
            value: Some(work),
        };
        let whole = self.ast.exprs.alloc(whole, at_work.clone());
        let work = Expr::Closure {
            params: vec![closure_param(hidden(span), None)],
            body: whole,
        };
        let work = self.ast.exprs.alloc(work, at_work);
        let given = self.all_given(given, span);
        let mut run = self.std_call("task", "run", vec![given, work], span);
        if let Expr::Call { type_args, .. } = &mut run {
            *type_args = types;
        }
        *body = Some(self.ast.exprs.alloc(run, span.clone()));
    }

    fn too_many_given(&mut self, count: usize, span: &Span) -> bool {
        if count > MAX_TUPLE {
            self.error_at(
                span.clone(),
                msg![
                    "a ",
                    code(Builtin::Task.name()),
                    format!(" is given at most {MAX_TUPLE} values, not {count}")
                ],
                advice("for more, declare a struct that holds them"),
            );
        }
        count > MAX_TUPLE
    }

    /// What a task is given, as one value: `()`, the only one, or a tuple of them.
    fn all_given(&mut self, given: Vec<Id<Expr>>, span: &Span) -> Id<Expr> {
        let all = match given[..] {
            [only] => return only,
            [] => Expr::Block {
                stmts: Vec::new(),
                value: None,
            },
            _ => self.tuple_expr(given, span),
        };
        self.ast.exprs.alloc(all, span.clone())
    }

    /// The `at`th of the `count` values given: `given[1]`, or `given` if it's the only one. What's
    /// wrong with it is said where the value is written.
    fn given_at(&mut self, at: usize, count: usize, span: &Span) -> Id<Expr> {
        let path = Path {
            segments: vec![hidden(span)],
            written: None,
        };
        let given = self.ast.exprs.alloc(Expr::Var(path), span.clone());
        if count == 1 {
            return given;
        }
        let index = self.ast.exprs.alloc(Expr::Int(at as _), span.clone());
        let value = Expr::Index {
            object: given,
            index,
        };
        self.ast.exprs.alloc(value, span.clone())
    }
}

fn hidden(span: &Span) -> Ident {
    Ident {
        name: GIVEN.into(),
        span: span.clone(),
    }
}
