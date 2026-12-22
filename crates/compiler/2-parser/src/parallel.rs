//! `@parallel for x in &mut xs { … }`, a loop over every core: read as the call it stands for,
//! `som::parallel::for_each(&mut xs, (_, x) => { … })`, so all that's asked of one is asked of it.

use som_ast::{Child, Expr, Id, Ident, Path, Span, Stmt};
use som_base::message::code;
use som_base::msg;
use som_lang::Builtin;
use som_lexer::TokenKind;

use crate::Parser;

const MODULE: [&str; 2] = ["som", "parallel"];
const FOR_EACH: &str = "for_each";
/// A list's own way to its items, each to change.
const ITER_MUT: &str = "iter_mut";

impl Parser<'_> {
    pub(crate) fn parse_parallel_for(&mut self) -> Option<Id<Stmt>> {
        let start = self.current_span();
        self.advance();
        self.expect(TokenKind::For, "a `for`: `@parallel for x in &mut xs { … }`")?;
        let name = self.parse_ident("a name for each value")?;
        let index = match self.eat(TokenKind::Comma) {
            true => self.parse_ident("a name for each value's place")?,
            false => Ident {
                name: "_".into(),
                span: name.span.clone(),
            },
        };
        self.expect(TokenKind::In, "`in` and what to loop over")?;
        let items = self.parse_condition()?;
        let items = self.items_to_change(items);
        let header = self.span_from(&start);
        let looped = self.parse_for_body(start, false, name.clone(), items)?;
        let Stmt::For { body, .. } = self.ast.stmts[looped].clone() else {
            return Some(looped);
        };
        for &stmt in &body {
            self.end_values_not_loops(Child::Stmt(stmt), &name, &mut Vec::new());
        }

        let whole = self.ast.stmts.span(looped).clone();
        let block = Expr::Block {
            stmts: body,
            value: None,
        };
        let block = self.ast.exprs.alloc(block, whole);
        let params = [index, name].map(|name| crate::expr::closure_param(name, None));
        let each = Expr::Closure {
            params: params.into(),
            body: block,
        };
        let each = self.ast.exprs.alloc(each, header.clone());
        self.ast.parallel_bodies.insert(each);
        let part = |name: &str| Ident {
            name: name.into(),
            span: header.clone(),
        };
        let path = |segments: Vec<Ident>| Path {
            segments,
            variant: None,
        };
        let module: Vec<Ident> = MODULE.map(part).into();
        self.ast.modules[self.module]
            .block_uses
            .push(path(module.clone()));
        let call = Expr::Call {
            callee: path([module, vec![part(FOR_EACH)]].concat()),
            owner_args: Vec::new(),
            type_args: Vec::new(),
            args: vec![items, each],
        };
        let call = self.ast.exprs.alloc(call, header);
        *self.ast.stmts.get_mut(looped) = Stmt::Expr(call);
        Some(looped)
    }

    /// `&mut xs`, also for `xs.iter_mut()`. A range or a `&xs` gives nothing to change, which is
    /// all such a loop can do.
    fn items_to_change(&mut self, items: Id<Expr>) -> Id<Expr> {
        let span = self.ast.exprs.span(items).clone();
        let hint = match &self.ast.exprs[items] {
            Expr::MethodCall {
                receiver,
                method,
                args,
            } if &*method.name == ITER_MUT && args.is_empty() => {
                let expr = *receiver;
                let borrow = Expr::Borrow {
                    mutable: true,
                    expr,
                };
                return self.ast.exprs.alloc(borrow, span);
            }
            Expr::Range { .. } => msg![
                "loop over what it changes, ",
                code("&mut xs"),
                ", or make a list with ",
                code("parallel::map(count, i => …)")
            ],
            Expr::Borrow { mutable: false, .. } => {
                msg!["loop over ", code("&mut"), " of it"]
            }
            _ => return items,
        };
        self.error_at(
            span,
            msg!["a ", code(format!("{} for", Builtin::Parallel.name())), " changes each value in its place"],
            hint,
        );
        items
    }

    /// The body is a function called for each value: `continue` returns from it. A `break`,
    /// `return` or `fail` would have to stop the other cores, which may be past it. `loops` are
    /// those inside it that `child` is in, by their variable if they have one.
    fn end_values_not_loops(
        &mut self,
        child: Child,
        name: &Ident,
        loops: &mut Vec<Option<Ident>>,
    ) {
        let mut children = Vec::new();
        let mut inside = None;
        match child {
            Child::Expr(id) => {
                let span = self.ast.exprs.span(id).clone();
                match &self.ast.exprs[id] {
                    Expr::Closure { .. } => return,
                    Expr::Raise(_) => return self.reject_jump("fail", span),
                    Expr::Propagate(_) => return self.reject_jump("?", span),
                    expr => expr.for_each_child(|c| children.push(c)),
                }
            }
            Child::Stmt(id) => {
                let span = self.ast.stmts.span(id).clone();
                let stmt = self.ast.stmts[id].clone();
                match &stmt {
                    Stmt::Continue(target) | Stmt::Break(target) => {
                        let goes_on = matches!(stmt, Stmt::Continue(_));
                        let within = match target {
                            Some(target) => (loops.iter().flatten()).any(|l| l.name == target.name),
                            None => !loops.is_empty(),
                        };
                        let this_one = target.as_ref().is_none_or(|t| t.name == name.name);
                        match (within, goes_on && this_one) {
                            (true, _) => {}
                            (false, true) => *self.ast.stmts.get_mut(id) = Stmt::Return(None),
                            (false, false) if goes_on => self.reject_jump("continue", span),
                            (false, false) => self.reject_jump("break", span),
                        }
                        return;
                    }
                    Stmt::Return(_) => return self.reject_jump("return", span),
                    Stmt::For { name, .. } => inside = Some(Some(name.clone())),
                    Stmt::Loop { .. } | Stmt::While { .. } => inside = Some(None),
                    _ => {}
                }
                stmt.for_each_child(|c| children.push(c));
            }
        }
        let depth = loops.len();
        loops.extend(inside);
        for child in children {
            self.end_values_not_loops(child, name, loops);
        }
        loops.truncate(depth);
    }

    fn reject_jump(&mut self, keyword: &str, span: Span) {
        let instead = match keyword {
            "fail" | "?" => msg!["deal with the failure here"],
            _ => msg![code("continue"), " skips the rest of this one"],
        };
        self.error_at(
            span,
            msg![
                "a ",
                code(format!("{} for", Builtin::Parallel.name())),
                " can't be left with ",
                code(keyword.to_string())
            ],
            msg!["other cores may be past this value already: ", instead],
        );
    }
}
