//! `@task build(id, ground)`, a call done beside the program: read as the one it stands for,
//! `som::task::run((id, ground), given => build(given[0], given[1]))`. What it's given is worked
//! out here and moved into the job, and so is what a method is called on.

use som_ast::{Expr, Id, Ident, Span};
use som_base::message::code;
use som_base::msg;
use som_lang::Builtin;

use crate::Parser;
use crate::expr::closure_param;
use crate::grammar::Bp;
use crate::tuple::MAX_TUPLE;

/// What the job is given, in a variable no code can name.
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
        if given.len() > MAX_TUPLE {
            self.error_at(
                span,
                msg![
                    "a ",
                    code(Builtin::Task.name()),
                    format!(" is given at most {MAX_TUPLE} values, not {}", given.len())
                ],
                "for more, declare a struct that holds them",
            );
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
        let given = match given[..] {
            [only] => only,
            [] => {
                let nothing = Expr::Block {
                    stmts: Vec::new(),
                    value: None,
                };
                self.ast.exprs.alloc(nothing, span.clone())
            }
            _ => {
                let tuple = self.tuple_expr(given, &span);
                self.ast.exprs.alloc(tuple, span.clone())
            }
        };
        let run = self.std_call("task", "run", vec![given, work], &span);
        // The call's node becomes the whole, so no unreferenced one is left behind.
        self.ast.exprs.replace(call, run, span);
        Some(call)
    }

    /// The `at`th of the `count` values given: `given[1]`, or `given` if it's the only one. What's
    /// wrong with it is said where the value is written.
    fn given_at(&mut self, at: usize, count: usize, span: &Span) -> Id<Expr> {
        let path = som_ast::Path {
            segments: vec![hidden(span)],
            variant: None,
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
