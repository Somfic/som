//! `[a, for t in ts { b }, if c { d }]`: an array with a `for` or an `if` among its items gives
//! a `List` of however many they come to. It's read as the block that makes it,
//! `{ let mut list = List::empty(); list.push(a); for t in ts { list.push(b) }; …; list }`.

use som_ast::{COLLECTED, Expr, Id, Ident, Path, Stmt};
use som_base::Span;
use som_lexer::TokenKind;

use crate::Parser;

/// An item of an array.
pub(crate) enum Item {
    One(Id<Expr>),
    /// A `for` or an `if`, giving any number of them.
    Any(Id<Stmt>),
}

impl Parser<'_> {
    pub(crate) fn parse_array_item(&mut self) -> Option<Item> {
        let start = self.current_span();
        let item = match self.peek() {
            TokenKind::For => return Some(Item::Any(self.parse_for()?)),
            TokenKind::If => {
                let parts = self.parse_if_parts(true)?;
                if !parts.gives_value() {
                    return Some(Item::Any(self.if_stmt(parts)));
                }
                let whole = self.if_expr(parts);
                self.parse_operators_after(whole, &start, 0)?
            }
            _ => self.parse_expr()?,
        };
        Some(match self.gives_several(item) {
            true => Item::Any(self.expr_stmt(item)),
            false => Item::One(item),
        })
    }

    /// The array of `items`, whose `[` is at `open`.
    pub(crate) fn array_of(&mut self, items: Vec<Item>, open: &Span) -> Expr {
        if items.iter().all(|item| matches!(item, Item::One(_))) {
            let one = |item| match item {
                Item::One(expr) => Some(expr),
                Item::Any(_) => None,
            };
            return Expr::Array(items.into_iter().filter_map(one).collect());
        }
        let mut callee = self.std_path("data", "List", open);
        callee.segments.push(named("empty", open));
        let empty = Expr::Call {
            callee,
            owner_args: Vec::new(),
            type_args: Vec::new(),
            args: Vec::new(),
        };
        let made = Stmt::Let {
            name: named(COLLECTED, open),
            mutable: true,
            ty: None,
            value: self.ast.exprs.alloc(empty, open.clone()),
        };
        let mut stmts = vec![self.ast.stmts.alloc(made, open.clone())];
        for item in items {
            let stmt = match item {
                Item::One(expr) => self.expr_stmt(expr),
                Item::Any(stmt) => stmt,
            };
            self.collect(stmt, open);
            stmts.push(stmt);
        }
        let value = Some(self.list_var(open));
        Expr::Block { stmts, value }
    }

    /// Adds each value `stmt` gives to the list: those of its body, for a `for` or an `if`.
    fn collect(&mut self, stmt: Id<Stmt>, open: &Span) {
        match self.ast.stmts[stmt].clone() {
            Stmt::For { body, .. } => body.into_iter().for_each(|s| self.collect(s, open)),
            Stmt::If { then, otherwise, .. } => (then.into_iter())
                .chain(otherwise.into_iter().flatten())
                .for_each(|s| self.collect(s, open)),
            Stmt::Expr(expr) if self.gives_several(expr) => self.collect_branches(expr, open),
            Stmt::Expr(expr) => match self.ast.exprs[expr].clone() {
                Expr::Assign { .. } | Expr::Hole => {}
                // What the parser writes some statements as, `for x, i in xs`.
                Expr::Block { stmts, value: None } => {
                    stmts.into_iter().for_each(|s| self.collect(s, open))
                }
                _ => {
                    let push = Expr::MethodCall {
                        receiver: self.list_var(open),
                        method: named("push", open),
                        args: vec![expr],
                    };
                    let span = self.ast.exprs.span(expr).clone();
                    let push = self.ast.exprs.alloc(push, span);
                    self.ast.collected.insert(push);
                    *self.ast.stmts.get_mut(stmt) = Stmt::Expr(push);
                }
            },
            _ => {}
        }
    }

    /// `if c { a⏎ b } else { d }`, read as giving a value: made a statement, whose branches give
    /// all of theirs.
    fn collect_branches(&mut self, whole: Id<Expr>, open: &Span) {
        let Expr::Conditional {
            condition,
            then,
            otherwise,
        } = self.ast.exprs[whole]
        else {
            unreachable!("only an `if` gives several")
        };
        let [then, otherwise] = [then, otherwise].map(|branch| {
            if let Expr::Block { stmts, value } = self.ast.exprs[branch].clone() {
                let last = value.map(|value| self.expr_stmt(value));
                let span = self.ast.exprs.span(branch).clone();
                let stmts = stmts.into_iter().chain(last).collect();
                let block = Expr::Block { stmts, value: None };
                self.ast.exprs.replace(branch, block, span);
            }
            let stmt = self.expr_stmt(branch);
            self.collect(stmt, open);
            vec![stmt]
        });
        let span = self.ast.exprs.span(whole).clone();
        let chosen = Stmt::If {
            condition,
            then,
            otherwise: Some(otherwise),
        };
        let stmts = vec![self.ast.stmts.alloc(chosen, span.clone())];
        let block = Expr::Block { stmts, value: None };
        self.ast.exprs.replace(whole, block, span);
    }

    /// Whether `expr` is an `if … else …` with a branch that gives more than the value it ends in.
    fn gives_several(&self, expr: Id<Expr>) -> bool {
        let Expr::Conditional { then, otherwise, .. } = self.ast.exprs[expr] else {
            return false;
        };
        [then, otherwise].into_iter().any(|branch| {
            self.gives_several(branch)
                || match &self.ast.exprs[branch] {
                    Expr::Block { stmts, value } => {
                        stmts.iter().any(|&s| self.gives_any(s))
                            || value.is_some_and(|v| self.gives_several(v))
                    }
                    _ => false,
                }
        })
    }

    fn gives_any(&self, stmt: Id<Stmt>) -> bool {
        match &self.ast.stmts[stmt] {
            Stmt::For { body, .. } => body.iter().any(|&s| self.gives_any(s)),
            Stmt::If { then, otherwise, .. } => (then.iter())
                .chain(otherwise.iter().flatten())
                .any(|&s| self.gives_any(s)),
            Stmt::Expr(expr) => match &self.ast.exprs[*expr] {
                Expr::Assign { .. } | Expr::Hole => false,
                Expr::Block { stmts, value: None } => stmts.iter().any(|&s| self.gives_any(s)),
                _ => true,
            },
            _ => false,
        }
    }

    fn list_var(&mut self, open: &Span) -> Id<Expr> {
        let path = Path {
            segments: vec![named(COLLECTED, open)],
            written: None,
        };
        self.ast.exprs.alloc(Expr::Var(path), open.clone())
    }
}

fn named(name: &str, span: &Span) -> Ident {
    Ident {
        name: name.into(),
        span: span.clone(),
    }
}
