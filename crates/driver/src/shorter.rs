//! Code that says what it means the long way round, in the program's own files: each has a
//! shorter form that means the same, `som check --hints` says which, and `--fix` writes it.

use std::collections::{HashMap, HashSet};

use som_ast::{Ast, BinOp, Child, Expr, Id, Item, Part, Pattern, Span, Stmt, TypeExpr};
use som_base::message::code;
use som_base::{Diagnostic, Fix, Label, Message, msg};
use som_resolve::{DefId, DefKind, Names};
use som_typeck::{Ty, Typed};

#[derive(Clone, Debug)]
pub struct Shorter {
    pub kind: ShorterKind,
    /// What it's about.
    pub at: Span,
    pub message: Message,
    pub label: Message,
    /// What it's written as instead: the fix's title and edits.
    pub fix: Option<(Message, Vec<(Span, String)>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShorterKind {
    /// `for x in xs { if c { … } }`: `for x in xs if c { … }`.
    LoopCondition,
    /// `if c { return x }`: `return x if c`, and the same of `break` and `continue`.
    GuardedJump,
    /// `self.x` in a method: `.x`.
    SelfDot,
    /// `Point { x: x }`: `Point { x }`.
    FieldShorthand,
    /// `fn f() -> i32 { e }`: `fn f() -> i32 = e`.
    ExpressionBody,
    /// `!(a < b)` of integers: `a >= b`.
    NegatedComparison,
    /// `!!x`: `x`.
    DoubleNot,
    /// `let mut x = 0` and then `if c { x = 1 } else { x = 2 }`: `let x = if c { 1 } else { 2 }`.
    SetByIf,
    /// `impl Drop for T { fn drop(&mut self) {} }`.
    EmptyDrop,
    /// `x else return none` in a function giving a `T?`, and `x else e => fail e` in one
    /// giving a `T!`: `x?`.
    PassedOn,
    /// `if x { x } else { y }` of an optional `x`: `x else y`.
    IfElse,
    /// `if a > b { a } else { b }` of integers: `a.max(b)`, and `min` of the other order.
    MinMax,
    /// `if x < 0 { 0 } else if x > 9 { 9 } else { x }` of integers: `x.clamp(0, 9)`.
    Clamp,
    /// `if a > b { a - b } else { 0 }` of unsigned integers: `a -| b`.
    SaturatingSubtract,
    /// `for i in 0..xs.len { … xs[i] … }` of numbers, where `i` is only that: `for x in xs`.
    IndexLoop,
    /// `"{s}"` of a `string`: `s`.
    NeedlessInterpolation,
    /// `x + 0`, `x * 1`, `x << 0` and the like of integers: `x`.
    IdentityOperation,
    /// `if c { a } else { a }`: `a`.
    SameBranches,
    /// `impl Copy for Point {}`: `@Copy` above `struct Point`.
    CopyAttribute,
}

impl Shorter {
    pub fn to_diagnostic(&self) -> Diagnostic {
        let mut diagnostic = Diagnostic::hint(self.message.clone())
            .with_label(Label::primary(self.at.clone(), self.label.clone()));
        if let Some((title, edits)) = &self.fix {
            diagnostic = diagnostic.with_fix(Fix {
                title: title.clone(),
                edits: edits.clone(),
            });
        }
        diagnostic
    }
}

/// Everything in the program's own code that has a shorter form, in the order it's written.
pub(crate) fn find(ast: &Ast, names: &Names, typed: &Typed) -> Vec<Shorter> {
    let files: HashSet<&str> = (ast.modules.iter_with_ids())
        .filter(|(m, _)| mine(ast, *m))
        .flat_map(|(_, module)| module.files.iter().map(|f| f.identifier()))
        .collect();
    let cx = Cx {
        ast,
        names,
        typed,
        parents: parents(ast),
        locals: locals(ast, names),
    };
    let mut found = Vec::new();
    for (id, stmt) in ast.stmts.iter() {
        if !mine(ast, id) {
            continue;
        }
        match stmt {
            Stmt::For { .. } => {
                found.extend(cx.loop_condition(id));
                found.extend(cx.index_loop(id));
            }
            Stmt::If { .. } => {
                found.extend(cx.guarded_jump(id));
                found.extend(cx.same_statements(id));
            }
            _ => {}
        }
    }
    for (id, expr) in ast.exprs.iter() {
        if !mine(ast, id) {
            continue;
        }
        match expr {
            Expr::Field { object, .. } => found.extend(cx.self_dot(*object)),
            Expr::MethodCall { receiver, .. } => found.extend(cx.self_dot(*receiver)),
            Expr::Construct { ty, fields, .. } => found.extend(cx.field_shorthands(ty, fields)),
            Expr::Not(inner) => found.extend(cx.negated(id, *inner)),
            Expr::Binary { op, lhs, rhs } => found.extend(cx.identity(id, *op, *lhs, *rhs)),
            Expr::Fallback { optional, fallback } => {
                found.extend(cx.none_passed_on(id, *optional, *fallback))
            }
            Expr::Recover {
                failable,
                error,
                body,
            } => found.extend(cx.failure_passed_on(id, *failable, *error, *body)),
            Expr::Conditional {
                condition,
                then,
                otherwise,
            } => {
                found.extend(cx.if_else(id, *condition, *then, *otherwise));
                found.extend(cx.bounded(id, *condition, *then, *otherwise));
                found.extend(cx.same_branches(id, *condition, *then, *otherwise));
            }
            Expr::Interpolated(parts) => found.extend(cx.interpolation(id, parts)),
            Expr::Block { stmts, value } => found.extend(cx.set_by_if(stmts, *value)),
            _ => {}
        }
    }
    for (id, stmt) in ast.stmts.iter() {
        if !mine(ast, id) {
            continue;
        }
        match stmt {
            Stmt::Loop { body } | Stmt::While { body, .. } | Stmt::For { body, .. } => {
                found.extend(cx.set_by_if(body, None))
            }
            Stmt::If {
                then, otherwise, ..
            } => {
                found.extend(cx.set_by_if(then, None));
                if let Some(otherwise) = otherwise {
                    found.extend(cx.set_by_if(otherwise, None));
                }
            }
            _ => {}
        }
    }
    for (f, _) in ast.funcs.iter() {
        if mine(ast, f) {
            found.extend(cx.expression_body(f));
        }
    }
    found.extend(cx.empty_drops());
    found.extend(cx.copy_attributes());
    found.retain(|s| {
        s.at.length > 0
            && files.contains(s.at.source.identifier())
            && !cx.in_reflected(&s.at)
            && (s.fix.iter().flat_map(|(_, edits)| edits))
                .all(|(span, _)| files.contains(span.source.identifier()))
    });
    let mut seen = HashSet::new();
    found.retain(|s| seen.insert((s.kind, key(&s.at))));
    found.sort_by_key(|s| key(&s.at));
    found
}

fn key(span: &Span) -> (String, usize) {
    (span.source.identifier().to_string(), span.start_offset)
}

fn mine<T>(ast: &Ast, id: Id<T>) -> bool {
    id.unit() == ast.unit
}

/// What each expression and statement is part of.
struct Parents {
    exprs: HashMap<Id<Expr>, Child>,
    stmts: HashMap<Id<Stmt>, Child>,
}

fn parents(ast: &Ast) -> Parents {
    let mut parents = Parents {
        exprs: HashMap::new(),
        stmts: HashMap::new(),
    };
    let mut note = |parent: Child, child: Child| match child {
        Child::Expr(e) => {
            parents.exprs.insert(e, parent);
        }
        Child::Stmt(s) => {
            parents.stmts.insert(s, parent);
        }
    };
    for (id, expr) in ast.exprs.iter() {
        if mine(ast, id) {
            expr.for_each_child(|c| note(Child::Expr(id), c));
        }
    }
    for (id, stmt) in ast.stmts.iter() {
        if mine(ast, id) {
            stmt.for_each_child(|c| note(Child::Stmt(id), c));
        }
    }
    parents
}

/// Each `let` of the program's own, and the variable it declares.
fn locals(ast: &Ast, names: &Names) -> HashMap<Id<Stmt>, DefId> {
    (names.defs.iter_with_ids())
        .filter_map(|(def, d)| match d.kind {
            DefKind::Local(stmt) if mine(ast, stmt) => Some((stmt, def)),
            _ => None,
        })
        .collect()
}

/// How loosely what replaces an expression binds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Binds {
    /// `a >= b`.
    Comparison,
    /// `x else y`.
    Fallback,
}

struct Cx<'a> {
    ast: &'a Ast,
    names: &'a Names,
    typed: &'a Typed,
    parents: Parents,
    locals: HashMap<Id<Stmt>, DefId>,
}

impl Cx<'_> {
    fn span(&self, expr: Id<Expr>) -> &Span {
        self.ast.exprs.span(expr)
    }

    /// `expr`'s span with the parentheses around it, if it has any.
    fn outer(&self, expr: Id<Expr>) -> Span {
        match self.ast.parens.get(&expr).and_then(|p| p.last()) {
            Some(parens) => parens.clone(),
            None => self.span(expr).clone(),
        }
    }

    fn text(&self, expr: Id<Expr>) -> String {
        self.outer(expr).get_text().to_string()
    }

    fn ty(&self, expr: Id<Expr>) -> Option<&Ty> {
        (self.typed.is_checked_expr(expr)).then(|| self.typed.ty(self.typed.expr(expr)))
    }

    /// Whether `expr` binds as tightly as a call or a field: what's around it can't take it
    /// apart.
    fn is_postfix(&self, expr: Id<Expr>) -> bool {
        self.ast.parens.contains_key(&expr)
            || matches!(
                self.ast.exprs[expr],
                Expr::Var(_)
                    | Expr::Call { .. }
                    | Expr::MethodCall { .. }
                    | Expr::Field { .. }
                    | Expr::Index { .. }
                    | Expr::Propagate(_)
                    | Expr::Interpolated(_)
                    | Expr::Str(_)
            )
    }

    /// Whether an expression binding as loosely as `binds` can stand where `expr` is without
    /// parentheses, meaning the same.
    fn room_for(&self, expr: Id<Expr>, binds: Binds) -> bool {
        if self.ast.parens.contains_key(&expr) {
            return true;
        }
        let Some(&parent) = self.parents.exprs.get(&expr) else {
            // A function's body.
            return true;
        };
        let parent = match parent {
            Child::Stmt(s) => {
                return match &self.ast.stmts[s] {
                    Stmt::Let { .. } | Stmt::Return(_) | Stmt::Expr(_) => true,
                    Stmt::If { condition, .. } | Stmt::While { condition, .. } => {
                        *condition == expr && binds == Binds::Comparison
                    }
                    _ => false,
                };
            }
            Child::Expr(e) => e,
        };
        match &self.ast.exprs[parent] {
            Expr::Call { .. } | Expr::CallValue { .. } | Expr::Array(_) => true,
            Expr::Construct { fields, .. } => fields.iter().any(|(_, v)| *v == expr),
            Expr::MethodCall { args, .. } => args.contains(&expr),
            Expr::Interpolated(_) | Expr::Closure { .. } => true,
            Expr::Block { value, .. } => *value == Some(expr),
            Expr::Assign { value, .. } => *value == expr,
            Expr::Match { scrutinee, .. } => *scrutinee != expr,
            Expr::Binary {
                op: BinOp::And | BinOp::Or,
                ..
            } => binds == Binds::Comparison,
            Expr::Conditional { condition, .. } => *condition == expr && binds == Binds::Comparison,
            _ => false,
        }
    }

    /// Whether an `if` or `while` around `expr` checks what it is, written the same: inside
    /// it, it's what the optional holds.
    fn checked_around(&self, expr: Id<Expr>) -> bool {
        let written = self.text(expr);
        let mut at = Child::Expr(expr);
        loop {
            let parent = match at {
                Child::Expr(e) => self.parents.exprs.get(&e),
                Child::Stmt(s) => self.parents.stmts.get(&s),
            };
            let Some(&p) = parent else {
                return false;
            };
            let condition = match p {
                Child::Expr(e) => match &self.ast.exprs[e] {
                    Expr::Conditional { condition, .. } => Some(*condition),
                    _ => None,
                },
                Child::Stmt(s) => match &self.ast.stmts[s] {
                    Stmt::If { condition, .. } | Stmt::While { condition, .. } => Some(*condition),
                    _ => None,
                },
            };
            if condition.is_some_and(|c| c != expr && self.text(c) == written) {
                return true;
            }
            at = p;
        }
    }

    /// Whether `span` is inside an `@for`'s body, written out again for each thing it goes
    /// through.
    fn in_reflected(&self, span: &Span) -> bool {
        let inside = |body: &Span| {
            body.source.identifier() == span.source.identifier()
                && body.start_offset <= span.start_offset
                && end(span) <= end(body)
        };
        let ast = self.ast;
        (ast.reflected_bodies.iter().map(|(_, body)| body))
            .chain(ast.reflected.iter().map(|r| &r.body))
            .chain(ast.generic_reflected.iter().map(|r| &r.body))
            .any(inside)
            || (ast.settled.iter())
                .map(|&s| ast.stmts.span(s))
                .any(|s| starts_with_word(&s.get_text(), "@for") && inside(s))
    }

    /// Whether `expr` is inside an anonymous function, where a `return` leaves that.
    fn in_closure(&self, expr: Id<Expr>) -> bool {
        let mut at = Child::Expr(expr);
        loop {
            let parent = match at {
                Child::Expr(e) => self.parents.exprs.get(&e),
                Child::Stmt(s) => self.parents.stmts.get(&s),
            };
            match parent {
                Some(&Child::Expr(e)) if matches!(self.ast.exprs[e], Expr::Closure { .. }) => {
                    return true;
                }
                Some(&p) => at = p,
                None => return false,
            }
        }
    }

    /// `for x in xs { if c { … } }`, the `if` all the loop does: `for x in xs if c { … }`.
    fn loop_condition(&self, id: Id<Stmt>) -> Option<Shorter> {
        let Stmt::For { iterable, body, .. } = &self.ast.stmts[id] else {
            return None;
        };
        let [only] = body[..] else {
            return None;
        };
        let Stmt::If {
            condition,
            otherwise: None,
            ..
        } = &self.ast.stmts[only]
        else {
            return None;
        };
        let (whole, inner) = (self.ast.stmts.span(id), self.ast.stmts.span(only));
        if !starts_with_word(&whole.get_text(), "for")
            || !starts_with_word(&inner.get_text(), "if")
            || !same_file(&[whole, inner, &self.outer(*iterable)])
        {
            return None;
        }
        let text = whole.source.content();
        let after_iterable = end(&self.outer(*iterable));
        let (if_start, if_end, for_end) = (inner.start_offset, end(inner), end(whole));
        let open = after_iterable + text.get(after_iterable..if_start)?.find('{')?;
        let braces_only = text[after_iterable..open].trim().is_empty()
            && text[open + 1..if_start].trim().is_empty()
            && text[..for_end].ends_with('}')
            && text.get(if_end..for_end - 1)?.trim().is_empty();
        if !braces_only {
            return None;
        }
        let moved = self.reindent(inner, whole.start_offset)?;
        let condition = self.outer(*condition);
        Some(Shorter {
            kind: ShorterKind::LoopCondition,
            at: Span::from_range(if_start..end(&condition), whole.source.clone()),
            message: msg!["this ", code("if"), " can be written ", code("for … if …")],
            label: msg!["it's all the loop does"],
            fix: Some((
                msg!["write ", code("for … if …")],
                vec![(Span::from_range(open..for_end, whole.source.clone()), moved)],
            )),
        })
    }

    /// `for i in 0..xs.len { … xs[i] … }` of an array or slice of numbers that the loop doesn't
    /// change, with `i` used for nothing else: `for x in xs { … x … }`.
    fn index_loop(&self, id: Id<Stmt>) -> Option<Shorter> {
        let Stmt::For {
            name,
            iterable,
            body,
            ..
        } = &self.ast.stmts[id]
        else {
            return None;
        };
        let whole = self.ast.stmts.span(id);
        let Expr::Range {
            start: Some(start),
            end: Some(last),
            inclusive: false,
        } = self.ast.exprs[*iterable]
        else {
            return None;
        };
        let Expr::Field {
            object: xs,
            ref field,
        } = self.ast.exprs[last]
        else {
            return None;
        };
        let xs_text = self.text(xs);
        if !starts_with_word(&whole.get_text(), "for")
            || !matches!(self.ast.exprs[start], Expr::Int(0))
            || &*field.name != som_lang::LEN
            || !self.pure(xs)
            || xs_text.starts_with('.')
            || !self.unchanged(xs)
            || !same_file(&[whole, &self.outer(*iterable)])
        {
            return None;
        }
        // Numbers, which `for` gives as they are.
        let mut of = self.typed.ty(self.typed.expr(xs));
        if let Ty::Ref { to, .. } = of {
            of = self.typed.ty(*to);
        }
        let element = match of {
            Ty::Array { element, .. } | Ty::Slice(element) => self.typed.ty(*element),
            _ => return None,
        };
        if !matches!(element, Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char) {
            return None;
        }
        let var = *self.locals.get(&id)?;
        let mut reads = Vec::new();
        for &stmt in body {
            if !self.only_indexes(Child::Stmt(stmt), var, &xs_text, &mut reads) {
                return None;
            }
        }
        if reads.is_empty() {
            return None;
        }
        let body_text = {
            let (first, last) = (body.first()?, body.last()?);
            let (a, b) = (self.ast.stmts.span(*first), self.ast.stmts.span(*last));
            same_file(&[a, b])
                .then(|| a.source.content().get(a.start_offset..end(b)).map(str::to_string))
                .flatten()?
        };
        let item = element_name(&xs_text, &body_text, &name.name);
        let header = Span::from_range(
            name.span.start_offset..end(&self.outer(*iterable)),
            whole.source.clone(),
        );
        let mut edits = vec![(header, format!("{item} in {xs_text}"))];
        edits.extend(reads.iter().map(|&r| (self.span(r).clone(), item.clone())));
        Some(Shorter {
            kind: ShorterKind::IndexLoop,
            at: Span::from_range(
                whole.start_offset..end(&self.outer(*iterable)),
                whole.source.clone(),
            ),
            message: msg!["this loop can be written ", code(format!("for {item} in {xs_text}"))],
            label: msg![
                code(name.name.to_string()),
                " is only used to read ",
                code(format!("{xs_text}[{}]", name.name))
            ],
            fix: Some((
                msg!["write ", code(format!("for {item} in {xs_text}"))],
                edits,
            )),
        })
    }

    /// Whether `xs`, as it's written, is a reference that doesn't change what it's to, or a
    /// variable that isn't `mut`.
    fn unchanged(&self, xs: Id<Expr>) -> bool {
        if matches!(self.ty(xs), Some(Ty::Ref { mutable: false, .. })) {
            return true;
        }
        let Some(def) = self.names.expr(xs) else {
            return false;
        };
        match self.names.def(def).kind {
            DefKind::Local(stmt) => {
                matches!(self.ast.stmts[stmt], Stmt::Let { mutable: false, .. })
            }
            _ => false,
        }
    }

    /// Whether the variable `var` is used in `child` only as `xs[var]`, each of which is
    /// put in `reads`.
    fn only_indexes(&self, child: Child, var: DefId, xs: &str, reads: &mut Vec<Id<Expr>>) -> bool {
        let mut only = true;
        match child {
            Child::Stmt(stmt) => self.ast.stmts[stmt]
                .for_each_child(|c| only &= self.only_indexes(c, var, xs, reads)),
            Child::Expr(expr) => match self.ast.exprs[expr] {
                Expr::Index { object, index }
                    if self.text(object) == xs
                        && matches!(self.ast.exprs[index], Expr::Var(_))
                        && self.names.expr(index) == Some(var) =>
                {
                    reads.push(expr);
                }
                Expr::Var(_) => only = self.names.expr(expr) != Some(var),
                _ => self.ast.exprs[expr]
                    .for_each_child(|c| only &= self.only_indexes(c, var, xs, reads)),
            },
        }
        only
    }

    /// `span`'s text, moved to be as indented as the line `to` is on: each line after its
    /// first moved out as far as its first is. `None` where that would change what's in a
    /// text written over several lines, or a line isn't indented as far.
    fn reindent(&self, span: &Span, to: usize) -> Option<String> {
        let text = span.source.content();
        let source = span.get_text();
        if !source.contains('\n') {
            return Some(source.to_string());
        }
        let line_start = text[..span.start_offset].rfind('\n').map_or(0, |n| n + 1);
        if !text[line_start..span.start_offset].trim().is_empty() {
            return None;
        }
        let (from, to) = (indent_of(text, span.start_offset), indent_of(text, to));
        let extra = from.strip_prefix(to)?;
        let (start, stop) = (span.start_offset, end(span));
        let multiline_text = (self.ast.exprs.iter()).any(|(id, e)| {
            let at = self.span(id);
            matches!(e, Expr::Str(_) | Expr::Interpolated(_))
                && at.source.identifier() == span.source.identifier()
                && at.start_offset < stop
                && end(at) > start
                && at.get_text().contains('\n')
        });
        if multiline_text {
            return None;
        }
        let mut lines = source.split('\n');
        let mut out = vec![lines.next()?.to_string()];
        for line in lines {
            match line.trim().is_empty() {
                true => out.push(String::new()),
                false => out.push(line.strip_prefix(extra)?.to_string()),
            }
        }
        Some(out.join("\n"))
    }

    /// `if c { return x }`: `return x if c`, and the same of `break` and `continue`.
    fn guarded_jump(&self, id: Id<Stmt>) -> Option<Shorter> {
        let Stmt::If {
            condition,
            then,
            otherwise: None,
        } = &self.ast.stmts[id]
        else {
            return None;
        };
        let [jump] = then[..] else {
            return None;
        };
        let keyword = match &self.ast.stmts[jump] {
            Stmt::Return(value) => {
                // `return if a { 1 } else { 2 }` and the like read as a value with an `if`.
                if let Some(value) = value
                    && matches!(
                        self.ast.exprs[*value],
                        Expr::Conditional { .. } | Expr::Block { .. }
                    )
                {
                    return None;
                }
                "return"
            }
            Stmt::Break(_) => "break",
            Stmt::Continue(_) => "continue",
            _ => return None,
        };
        // `for x in xs { if c { break } }` is the loop's condition instead.
        if let Some(&Child::Stmt(parent)) = self.parents.stmts.get(&id)
            && let Stmt::For { body, .. } = &self.ast.stmts[parent]
            && body.len() == 1
        {
            return None;
        }
        let (whole, jump_span, condition) = (
            self.ast.stmts.span(id),
            self.ast.stmts.span(jump),
            self.outer(*condition),
        );
        if !same_file(&[whole, jump_span, &condition])
            || !starts_with_word(&whole.get_text(), "if")
            || !starts_with_word(&jump_span.get_text(), keyword)
        {
            return None;
        }
        let text = whole.source.content();
        // `@variant if c { return x }`: the `@variant` goes before the `if`.
        if text[..whole.start_offset].trim_end().ends_with(som_lang::Builtin::Variant.name()) {
            return None;
        }
        let jump_text = jump_span.get_text();
        let jump_text = jump_text.trim_end().trim_end_matches(';').trim_end();
        let condition_text = condition.get_text();
        // On one line, and with nothing a bare `return if …` would read as its value.
        if jump_text.contains('\n')
            || condition_text.contains('\n')
            || condition_text.contains('{')
            || has_word(&condition_text, "else")
            || has_word(jump_text, "if")
        {
            return None;
        }
        let (whole_end, jump_end) = (end(whole), end(jump_span));
        let between = text.get(end(&condition)..jump_span.start_offset)?.trim();
        let after = text.get(jump_end..whole_end)?.trim();
        if between != "{" || after.trim_start_matches(';').trim() != "}" {
            return None;
        }
        // `if c { return x } more()` on one line: the `;` the `}` stood for.
        let rest = &text[whole_end..];
        let rest = rest[..rest.find('\n').unwrap_or(rest.len())].trim_start();
        let ends = rest.is_empty() || rest.starts_with(['}', ';']) || rest.starts_with("//");
        let shown = format!("{jump_text} if {condition_text}");
        let written = match ends {
            true => shown.clone(),
            false => format!("{shown};"),
        };
        let title = match shown.len() <= 50 {
            true => msg!["write ", code(shown)],
            false => msg!["write ", code(format!("{keyword} … if …"))],
        };
        Some(Shorter {
            kind: ShorterKind::GuardedJump,
            at: Span::from_range(whole.start_offset..end(&condition), whole.source.clone()),
            message: msg!["this ", code("if"), " can be written ", code(format!("{keyword} … if …"))],
            label: msg!["it only guards the ", code(keyword)],
            fix: Some((title, vec![(whole.clone(), written)])),
        })
    }

    /// `self.x` and `self.f()` in a method: `.x`, `.f()`.
    fn self_dot(&self, object: Id<Expr>) -> Option<Shorter> {
        let Expr::Var(path) = &self.ast.exprs[object] else {
            return None;
        };
        let [segment] = &path.segments[..] else {
            return None;
        };
        let at = self.span(object);
        if &*segment.name != som_lang::SELF_VALUE || &*at.get_text() != som_lang::SELF_VALUE {
            return None;
        }
        let def = self.names.expr(object)?;
        let d = self.names.def(def);
        if !matches!(d.kind, DefKind::Param { .. }) || &*d.name != som_lang::SELF_VALUE {
            return None;
        }
        let text = at.source.content();
        let after = &text[end(at)..];
        let name: String = (after.strip_prefix('.')?.chars())
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        // `.grouped<A, B>()` doesn't read as a call with type arguments.
        let rest = &after[1 + name.len()..];
        if name.is_empty()
            || name.starts_with(|c: char| c.is_ascii_digit())
            || rest.starts_with('<')
        {
            return None;
        }
        // In an `@for` over a type's fields, `self.f` is each field; `.f` isn't.
        if self.in_reflected(at) {
            return None;
        }
        if !dot_can_start(&text[..at.start_offset]) {
            return None;
        }
        Some(Shorter {
            kind: ShorterKind::SelfDot,
            at: at.clone(),
            message: msg![
                code(format!("self.{name}")),
                " can be written ",
                code(format!(".{name}"))
            ],
            label: msg!["in a method, ", code(".x"), " is ", code("self.x")],
            fix: Some((
                msg!["remove the ", code("self")],
                vec![(at.clone(), String::new())],
            )),
        })
    }

    /// `Point { x: x }`: `Point { x }`.
    fn field_shorthands(
        &self,
        ty: &som_ast::Path,
        fields: &[(som_ast::Ident, Id<Expr>)],
    ) -> Vec<Shorter> {
        let mut found = Vec::new();
        // `Point { x` is a constructor only with a capital and a `,` or `}` after the name.
        let capitalised =
            (ty.segments.last()).is_some_and(|s| s.name.starts_with(|c: char| c.is_uppercase()));
        for (name, value) in fields {
            let Expr::Var(path) = &self.ast.exprs[*value] else {
                continue;
            };
            let [segment] = &path.segments[..] else {
                continue;
            };
            let at = self.span(*value);
            if segment.name != name.name
                || path.written.is_some()
                || self.ast.parens.contains_key(value)
                || !same_file(&[at, &name.span])
                || at.start_offset <= name.span.start_offset
                || *at.get_text() != *name.name
                || *name.span.get_text() != *name.name
            {
                continue;
            }
            let text = at.source.content();
            if text.get(end(&name.span)..at.start_offset).map(str::trim) != Some(":") {
                continue;
            }
            let after = text[end(at)..].trim_start();
            let first = text[..name.span.start_offset].trim_end().ends_with('{');
            if first && !(capitalised && after.starts_with([',', '}'])) {
                continue;
            }
            let n = name.name.to_string();
            let whole = Span::from_range(name.span.start_offset..end(at), at.source.clone());
            found.push(Shorter {
                kind: ShorterKind::FieldShorthand,
                at: whole.clone(),
                message: msg![
                    code(format!("{n}: {n}")),
                    " can be written ",
                    code(n.clone())
                ],
                label: msg!["the field and the variable have the same name"],
                fix: Some((msg!["write ", code(n.clone()), " alone"], vec![(whole, n)])),
            });
        }
        found
    }

    /// A function whose block is one expression, `{ e }`: `= e`.
    fn expression_body(&self, f: Id<som_ast::Func>) -> Option<Shorter> {
        let func = &self.ast.funcs[f];
        let body = func.body?;
        let Expr::Block {
            stmts,
            value: Some(value),
        } = &self.ast.exprs[body]
        else {
            return None;
        };
        if !stmts.is_empty()
            || *func.name.span.get_text() != *func.name.name
            || matches!(
                self.ast.exprs[*value],
                Expr::Assign { .. } | Expr::Block { .. } | Expr::Hole
            )
        {
            return None;
        }
        // Without a `->`, a block gives nothing, but `= e` gives what `e` does.
        if func.returns.is_none() && !matches!(self.ty(*value), Some(Ty::Unit)) {
            return None;
        }
        let (block, inner) = (self.span(body), self.outer(*value));
        if !same_file(&[block, &inner]) {
            return None;
        }
        let text = block.source.content();
        let (open, close) = (block.start_offset, end(block));
        let braced = text[open..].starts_with('{') && text[..close].ends_with('}');
        if !braced
            || !text[open + 1..inner.start_offset].trim().is_empty()
            || !text.get(end(&inner)..close - 1)?.trim().is_empty()
        {
            return None;
        }
        // `= e` ends at the line's end, a `;` or a `}`.
        let rest = &text[close..];
        let rest = rest[..rest.find('\n').unwrap_or(rest.len())].trim_start();
        if !(rest.is_empty() || rest.starts_with("//") || rest.starts_with(['}', ';'])) {
            return None;
        }
        let moved = self.reindent(&inner, open)?;
        let before = text[..open].trim_end().len();
        Some(Shorter {
            kind: ShorterKind::ExpressionBody,
            at: Span::from_range(open..open + 1, block.source.clone()),
            message: msg!["this function's body can be written ", code("= …")],
            label: msg!["it's one expression"],
            fix: Some((
                msg!["write ", code("= …")],
                vec![(
                    Span::from_range(before..close, block.source.clone()),
                    format!(" = {moved}"),
                )],
            )),
        })
    }

    /// `!(a < b)` of integers: `a >= b`; `!(a == b)`: `a != b`; `!!x`: `x`.
    fn negated(&self, id: Id<Expr>, inner: Id<Expr>) -> Option<Shorter> {
        let whole = self.span(id);
        let text = whole.get_text();
        match &self.ast.exprs[inner] {
            Expr::Not(value) => {
                let bool_ = self.typed.table.bool;
                let plain = |e: Id<Expr>| {
                    self.typed.is_checked_expr(e)
                        && self.typed.expr(e) == bool_
                        && !self.typed.is_wrapped(e)
                };
                if !plain(*value) || !plain(inner) || self.ast.parens.contains_key(&inner) {
                    return None;
                }
                let value_text = self.text(*value);
                let rest = text.strip_prefix('!')?.trim_start().strip_prefix('!')?;
                if rest.trim_start() != value_text || !same_file(&[whole, &self.outer(*value)]) {
                    return None;
                }
                let bangs = Span::from_range(
                    whole.start_offset..self.outer(*value).start_offset,
                    whole.source.clone(),
                );
                Some(Shorter {
                    kind: ShorterKind::DoubleNot,
                    at: bangs.clone(),
                    message: msg![code("!!"), " isn't needed"],
                    label: msg!["two ", code("!"), "s cancel out"],
                    fix: Some((
                        msg!["remove the ", code("!!")],
                        vec![(bangs, String::new())],
                    )),
                })
            }
            Expr::Binary { op, lhs, rhs } => {
                let flipped = match op {
                    BinOp::LessThan => BinOp::GreaterThanOrEqual,
                    BinOp::GreaterThan => BinOp::LessThanOrEqual,
                    BinOp::LessThanOrEqual => BinOp::GreaterThan,
                    BinOp::GreaterThanOrEqual => BinOp::LessThan,
                    BinOp::Equals => BinOp::NotEquals,
                    BinOp::NotEquals => BinOp::Equals,
                    _ => return None,
                };
                // Of floats, `!(a < b)` holds of NaN, and `a >= b` doesn't. `!=` is `!(==)` of any
                // type: `Eq` has only `eq`.
                let ordered = |e: Id<Expr>| {
                    matches!(self.ty(e), Some(Ty::Int(_) | Ty::Char)) && !self.typed.is_wrapped(e)
                };
                let equality = matches!(op, BinOp::Equals | BinOp::NotEquals);
                if !equality && !(ordered(*lhs) && ordered(*rhs)) {
                    return None;
                }
                let parens = self.ast.parens.get(&inner)?;
                if parens.len() != 1
                    || !text.strip_prefix('!')?.trim_start().starts_with('(')
                    || !self.room_for(id, Binds::Comparison)
                    || !same_file(&[whole, &self.outer(*lhs), &self.outer(*rhs)])
                {
                    return None;
                }
                let written = format!(
                    "{} {} {}",
                    self.text(*lhs),
                    flipped.symbol(),
                    self.text(*rhs)
                );
                if written.contains('\n') {
                    return None;
                }
                Some(Shorter {
                    kind: ShorterKind::NegatedComparison,
                    at: whole.clone(),
                    message: msg![
                        code(text.to_string()),
                        " can be written ",
                        code(written.clone())
                    ],
                    label: msg!["the opposite comparison says the same"],
                    fix: Some((
                        msg!["write ", code(written.clone())],
                        vec![(whole.clone(), written)],
                    )),
                })
            }
            _ => None,
        }
    }

    /// `x else return none` in a function giving a `T?`: `x?`.
    fn none_passed_on(
        &self,
        id: Id<Expr>,
        optional: Id<Expr>,
        fallback: Id<Expr>,
    ) -> Option<Shorter> {
        let Expr::Block { stmts, value: None } = &self.ast.exprs[fallback] else {
            return None;
        };
        let [leave] = stmts[..] else {
            return None;
        };
        let Stmt::Return(Some(none)) = &self.ast.stmts[leave] else {
            return None;
        };
        if !matches!(self.ast.exprs[*none], Expr::None) {
            return None;
        }
        let Some(Ty::Optional(inner)) = self.ty(optional) else {
            return None;
        };
        if matches!(self.typed.ty(*inner), Ty::Optional(_)) || self.typed.is_narrowed(optional) {
            return None;
        }
        // Inside `if best { … }`, `best?` is of what `best` holds.
        if self.checked_around(optional) {
            return None;
        }
        let gone = self.span(fallback);
        if !starts_with_word(&gone.get_text(), "return") {
            return None;
        }
        self.passed_on(
            id,
            optional,
            msg![code("else return none"), " can be written ", code("?")],
            msg![code("?"), " passes ", code("none"), " on"],
        )
    }

    /// `x else e => fail e` in a function giving a `T!`: `x?`.
    fn failure_passed_on(
        &self,
        id: Id<Expr>,
        failable: Id<Expr>,
        error: Id<Pattern>,
        body: Id<Expr>,
    ) -> Option<Shorter> {
        let Pattern::Binding { name, .. } = &self.ast.patterns[error] else {
            return None;
        };
        let Expr::Raise(why) = &self.ast.exprs[body] else {
            return None;
        };
        let bound = self.names.pattern(error)?;
        if self.names.expr(*why) != Some(bound) || !matches!(self.ast.exprs[*why], Expr::Var(_)) {
            return None;
        }
        let n = &name.name;
        let said = format!("else {n} => fail {n}");
        self.passed_on(
            id,
            failable,
            msg![code(said), " can be written ", code("?")],
            msg![code("?"), " passes the failure on"],
        )
    }

    fn passed_on(
        &self,
        id: Id<Expr>,
        value: Id<Expr>,
        message: Message,
        label: Message,
    ) -> Option<Shorter> {
        if self.in_closure(id) {
            return None;
        }
        let (whole, value_span) = (self.span(id), self.outer(value));
        if !same_file(&[whole, &value_span]) || value_span.start_offset != whole.start_offset {
            return None;
        }
        let written = match self.is_postfix(value) {
            true => format!("{}?", self.text(value)),
            false => format!("({})?", self.text(value)),
        };
        let gone = Span::from_range(end(&value_span)..end(whole), whole.source.clone());
        let (title, edits) = match self.is_postfix(value) {
            true => (
                msg!["write ", code("?")],
                vec![(gone.clone(), "?".to_string())],
            ),
            false => (
                msg!["write ", code(written.clone())],
                vec![(whole.clone(), written)],
            ),
        };
        Some(Shorter {
            kind: ShorterKind::PassedOn,
            at: gone,
            message,
            label,
            fix: Some((title, edits)),
        })
    }

    /// `if x { x } else { y }` of an optional `x`: `x else y`.
    fn if_else(
        &self,
        id: Id<Expr>,
        condition: Id<Expr>,
        then: Id<Expr>,
        otherwise: Id<Expr>,
    ) -> Option<Shorter> {
        let whole = self.span(id);
        if !starts_with_word(&whole.get_text(), "if")
            || !matches!(self.ast.exprs[condition], Expr::Var(_) | Expr::Field { .. })
            || !matches!(self.ty(condition), Some(Ty::Optional(_)))
        {
            return None;
        }
        let value = self.only_value(then)?;
        let fallback = self.only_value(otherwise)?;
        if matches!(
            self.ast.exprs[fallback],
            Expr::Conditional { .. } | Expr::Block { .. } | Expr::Assign { .. }
        ) || !self.typed.is_narrowed(value)
            || self.text(value) != self.text(condition)
            || !self.room_for(id, Binds::Fallback)
            || !same_file(&[whole, &self.outer(fallback)])
        {
            return None;
        }
        let (x, y) = (self.text(condition), self.text(fallback));
        let written = format!("{x} else {y}");
        let short = match written.len() <= 50 && !written.contains('\n') {
            true => written.clone(),
            false => format!("{x} else …"),
        };
        Some(Shorter {
            kind: ShorterKind::IfElse,
            at: Span::from_range(
                whole.start_offset..end(&self.outer(condition)),
                whole.source.clone(),
            ),
            message: msg!["this ", code("if"), " can be written ", code(short.clone())],
            label: msg![
                code("else"),
                " gives what's after it where ",
                code(x),
                " is ",
                code("none")
            ],
            fix: Some((msg!["write ", code(short)], vec![(whole.clone(), written)])),
        })
    }

    /// `if a > b { a } else { b }`, `if x < 0 { 0 } else if x > 9 { 9 } else { x }` and
    /// `if a > b { a - b } else { 0 }` of integers: `a.max(b)`, `x.clamp(0, 9)`, `a -| b`.
    fn bounded(
        &self,
        id: Id<Expr>,
        condition: Id<Expr>,
        then: Id<Expr>,
        otherwise: Id<Expr>,
    ) -> Vec<Shorter> {
        let whole = self.span(id);
        if !starts_with_word(&whole.get_text(), "if") {
            return Vec::new();
        }
        let Some(Ty::Int(int)) = self.ty(id) else {
            return Vec::new();
        };
        // `fn max(self, other) = if self > other …` is what `max` is: it can't call itself.
        if self.inside_function(whole, &["min", "max", "clamp"]) {
            return Vec::new();
        }
        let (Some(then), Some(otherwise)) = (self.only_value(then), self.only_value(otherwise))
        else {
            return Vec::new();
        };
        let at = Span::from_range(
            whole.start_offset..end(&self.outer(condition)),
            whole.source.clone(),
        );
        let found = self
            .min_max(id, condition, then, otherwise)
            .or_else(|| self.clamp(id, condition, then, otherwise))
            .or_else(|| match int.is_signed() {
                true => None,
                false => self.saturating_subtract(id, condition, then, otherwise),
            });
        found
            .map(|(kind, written, label)| {
                let short = match written.len() <= 50 && !written.contains('\n') {
                    true => written.clone(),
                    false => format!("{}…", &written[..written.find('(').unwrap_or(0) + 1]),
                };
                Shorter {
                    kind,
                    at,
                    message: msg!["this ", code("if"), " can be written ", code(short.clone())],
                    label,
                    fix: Some((msg!["write ", code(short)], vec![(whole.clone(), written)])),
                }
            })
            .into_iter()
            .collect()
    }

    /// Whether `at` is in a function of the program's own called one of `names`, the innermost
    /// one it's in.
    fn inside_function(&self, at: &Span, names: &[&str]) -> bool {
        let innermost = (self.ast.funcs.iter())
            .filter(|&(f, _)| mine(self.ast, f))
            .map(|(f, func)| (self.ast.funcs.span(f), func))
            .filter(|(span, _)| {
                span.source.identifier() == at.source.identifier()
                    && span.start_offset <= at.start_offset
                    && at.start_offset < end(span)
            })
            .min_by_key(|(span, _)| span.length);
        innermost.is_some_and(|(_, func)| names.contains(&&*func.name.name))
    }

    /// `a < b` as its smaller and larger side: `(a, b)`, and `a > b` as `(b, a)`.
    fn sides(&self, condition: Id<Expr>) -> Option<(Id<Expr>, Id<Expr>)> {
        let Expr::Binary { op, lhs, rhs } = self.ast.exprs[condition] else {
            return None;
        };
        match op {
            BinOp::LessThan | BinOp::LessThanOrEqual => Some((lhs, rhs)),
            BinOp::GreaterThan | BinOp::GreaterThanOrEqual => Some((rhs, lhs)),
            _ => None,
        }
    }

    /// `x + 0`, `x - 0`, `x * 1`, `x / 1`, `x << 0`, `x | 0` and the like of integers, and `0 + x`,
    /// `1 * x` where the order doesn't matter: `x`.
    fn identity(&self, id: Id<Expr>, op: BinOp, lhs: Id<Expr>, rhs: Id<Expr>) -> Option<Shorter> {
        use BinOp::*;
        if !matches!(self.ty(id), Some(Ty::Int(_))) {
            return None;
        }
        let (zero, one) = (
            |e: Id<Expr>| matches!(self.ast.exprs[e], Expr::Int(0)),
            |e: Id<Expr>| matches!(self.ast.exprs[e], Expr::Int(1)),
        );
        // What's left, and the number it was done with: on the right of any, on the left of
        // those where the order doesn't matter.
        let (kept, number) = match op {
            Add | AddWrapping | AddSaturating | BitOr | BitXor if zero(lhs) => (rhs, lhs),
            Multiply | MultiplyWrapping | MultiplySaturating if one(lhs) => (rhs, lhs),
            Add | AddWrapping | AddSaturating | Subtract | SubtractWrapping | SubtractSaturating
            | BitOr | BitXor | ShiftLeft | ShiftRight
                if zero(rhs) =>
            {
                (lhs, rhs)
            }
            Multiply | MultiplyWrapping | MultiplySaturating | Divide if one(rhs) => (lhs, rhs),
            _ => return None,
        };
        let (whole, kept_span) = (self.span(id), self.outer(kept));
        if !same_file(&[whole, &kept_span, self.span(number)]) {
            return None;
        }
        let kept_text = kept_span.get_text().to_string();
        let written = whole.get_text();
        Some(Shorter {
            kind: ShorterKind::IdentityOperation,
            at: whole.clone(),
            message: msg![code(written.to_string()), " can be written ", code(kept_text.clone())],
            label: msg![
                "it ",
                if one(number) { "multiplies or divides by " } else { "adds, takes or combines " },
                code(self.span(number).get_text().to_string()),
                ", which changes nothing"
            ],
            fix: Some((
                msg!["write ", code(kept_text.clone()), " alone"],
                vec![(whole.clone(), kept_text)],
            )),
        })
    }

    /// `if c { a } else { a }`, as a value or as a statement: both branches are the same, so
    /// the condition decides nothing.
    fn same_branches(&self, id: Id<Expr>, condition: Id<Expr>, then: Id<Expr>, otherwise: Id<Expr>) -> Option<Shorter> {
        let whole = self.span(id);
        if !starts_with_word(&whole.get_text(), "if") {
            return None;
        }
        let (then, otherwise) = (self.only_value(then)?, self.only_value(otherwise)?);
        let value = self.text(then);
        if value.trim().is_empty()
            || value != self.text(otherwise)
            || !same_file(&[whole, &self.outer(condition), &self.outer(then)])
        {
            return None;
        }
        let at = Span::from_range(
            whole.start_offset..end(&self.outer(condition)),
            whole.source.clone(),
        );
        // Written once, the condition isn't worked out: only where that has no other effect.
        let fix = self.pure(condition).then(|| {
            (
                msg!["write ", code(value.clone()), " alone"],
                vec![(whole.clone(), value.clone())],
            )
        });
        Some(Shorter {
            kind: ShorterKind::SameBranches,
            at,
            message: msg!["both branches of this ", code("if"), " are ", code(value)],
            label: msg!["it gives the same either way"],
            fix,
        })
    }

    /// `if c { a; b } else { a; b }` as a statement.
    fn same_statements(&self, id: Id<Stmt>) -> Option<Shorter> {
        let Stmt::If {
            condition,
            then,
            otherwise: Some(otherwise),
        } = &self.ast.stmts[id]
        else {
            return None;
        };
        let texts = |body: &[Id<Stmt>]| -> Vec<String> {
            body.iter().map(|&s| self.ast.stmts.span(s).get_text().to_string()).collect()
        };
        let (a, b) = (texts(then), texts(otherwise));
        let whole = self.ast.stmts.span(id);
        if a.is_empty() || a != b || !starts_with_word(&whole.get_text(), "if") {
            return None;
        }
        let at = Span::from_range(
            whole.start_offset..end(&self.outer(*condition)),
            whole.source.clone(),
        );
        Some(Shorter {
            kind: ShorterKind::SameBranches,
            at,
            message: msg!["both branches of this ", code("if"), " do the same"],
            label: msg!["it does the same either way"],
            fix: None,
        })
    }

    /// Whether `expr` is worked out from numbers and variables alone: written twice, it's
    /// worked out twice, and once says the same.
    fn pure(&self, expr: Id<Expr>) -> bool {
        match &self.ast.exprs[expr] {
            Expr::Int(_) | Expr::Var(_) => true,
            Expr::Field { object, .. } => self.pure(*object),
            Expr::Cast { value, .. } => self.pure(*value),
            Expr::Neg(inner) => self.pure(*inner),
            Expr::Binary { lhs, rhs, .. } => self.pure(*lhs) && self.pure(*rhs),
            _ => false,
        }
    }

    /// `expr` written as the receiver of a method: in parentheses unless it binds as tightly.
    fn receiver(&self, expr: Id<Expr>) -> String {
        match self.is_postfix(expr) || matches!(self.ast.exprs[expr], Expr::Int(_)) {
            true => self.text(expr),
            false => format!("({})", self.text(expr)),
        }
    }

    /// The number `expr` is written as, `-1` too.
    fn number(&self, expr: Id<Expr>) -> Option<i128> {
        match self.ast.exprs[expr] {
            Expr::Int(n) => Some(n),
            Expr::Neg(inner) => match self.ast.exprs[inner] {
                Expr::Int(n) => Some(-n),
                _ => None,
            },
            _ => None,
        }
    }

    /// `if a > b { a } else { b }`: `a.max(b)`.
    fn min_max(
        &self,
        _id: Id<Expr>,
        condition: Id<Expr>,
        then: Id<Expr>,
        otherwise: Id<Expr>,
    ) -> Option<(ShorterKind, String, Message)> {
        let (small, big) = self.sides(condition)?;
        if !self.pure(small) || !self.pure(big) {
            return None;
        }
        let (a, b) = (self.text(then), self.text(otherwise));
        let method = if a == self.text(small) && b == self.text(big) {
            "min"
        } else if a == self.text(big) && b == self.text(small) {
            "max"
        } else {
            return None;
        };
        let label = match method {
            "min" => msg![code("min"), " gives the smaller of the two"],
            _ => msg![code("max"), " gives the larger of the two"],
        };
        Some((
            ShorterKind::MinMax,
            format!("{}.{method}({b})", self.receiver(then)),
            label,
        ))
    }

    /// `if x < lo { lo } else if x > hi { hi } else { x }` of two numbers written out, in
    /// either order: `x.clamp(lo, hi)`.
    fn clamp(
        &self,
        _id: Id<Expr>,
        condition: Id<Expr>,
        then: Id<Expr>,
        otherwise: Id<Expr>,
    ) -> Option<(ShorterKind, String, Message)> {
        let Expr::Conditional {
            condition: inner,
            then: inner_then,
            otherwise: inner_otherwise,
        } = self.ast.exprs[otherwise]
        else {
            return None;
        };
        let (inner_then, x) = (
            self.only_value(inner_then)?,
            self.only_value(inner_otherwise)?,
        );
        if !self.pure(x) {
            return None;
        }
        let (small1, big1) = self.sides(condition)?;
        let (small2, big2) = self.sides(inner)?;
        let x_text = self.text(x);
        // The first limit is below `x` when `x` is its smaller side, and the second above it.
        let (low, high) = if self.text(small1) == x_text
            && self.text(then) == self.text(big1)
            && self.text(big2) == x_text
            && self.text(inner_then) == self.text(small2)
        {
            (self.number(then)?, self.number(inner_then)?)
        } else if self.text(big1) == x_text
            && self.text(then) == self.text(small1)
            && self.text(small2) == x_text
            && self.text(inner_then) == self.text(big2)
        {
            (self.number(inner_then)?, self.number(then)?)
        } else {
            return None;
        };
        // `clamp` of limits the wrong way round gives the upper, which this doesn't.
        if low > high {
            return None;
        }
        Some((
            ShorterKind::Clamp,
            format!("{}.clamp({low}, {high})", self.receiver(x)),
            msg![code("clamp"), " keeps it from ", low.to_string(), " to ", high.to_string()],
        ))
    }

    /// `if a > b { a - b } else { 0 }`, and `if a < b { 0 } else { a - b }`, of unsigned
    /// numbers: `a -| b`.
    fn saturating_subtract(
        &self,
        id: Id<Expr>,
        condition: Id<Expr>,
        then: Id<Expr>,
        otherwise: Id<Expr>,
    ) -> Option<(ShorterKind, String, Message)> {
        let (small, big) = self.sides(condition)?;
        let difference = match (self.number(then), self.number(otherwise)) {
            (None, Some(0)) => then,
            (Some(0), None) => otherwise,
            _ => return None,
        };
        let Expr::Binary {
            op: BinOp::Subtract,
            lhs: a,
            rhs: b,
        } = self.ast.exprs[difference]
        else {
            return None;
        };
        // `a - b` is given where `a` isn't below `b`: where the condition holds if `a` is its
        // larger side, and where it doesn't if `a` is its smaller.
        let in_order = match difference == then {
            true => self.text(a) == self.text(big) && self.text(b) == self.text(small),
            false => self.text(a) == self.text(small) && self.text(b) == self.text(big),
        };
        if !in_order
            || !self.pure(a)
            || !self.pure(b)
            || !self.room_for(id, Binds::Comparison)
        {
            return None;
        }
        let wrap = |e: Id<Expr>| match self.is_postfix(e) || matches!(self.ast.exprs[e], Expr::Int(_)) {
            true => self.text(e),
            false => format!("({})", self.text(e)),
        };
        Some((
            ShorterKind::SaturatingSubtract,
            format!("{} -| {}", wrap(a), wrap(b)),
            msg![code("-|"), " stops at 0 instead of going below it"],
        ))
    }

    /// The expression a branch is: `e` of `{ e }`, with nothing else in its braces.
    fn only_value(&self, branch: Id<Expr>) -> Option<Id<Expr>> {
        match &self.ast.exprs[branch] {
            Expr::Block {
                stmts,
                value: Some(value),
            } if stmts.is_empty() => {
                let (block, inner) = (self.span(branch), self.outer(*value));
                let text = block.source.content();
                let braced = same_file(&[block, &inner])
                    && text[block.start_offset..].starts_with('{')
                    && text[..end(block)].ends_with('}')
                    && text
                        .get(block.start_offset + 1..inner.start_offset)?
                        .trim()
                        .is_empty()
                    && text.get(end(&inner)..end(block) - 1)?.trim().is_empty();
                braced.then_some(*value)
            }
            Expr::Block { .. } => None,
            _ => Some(branch),
        }
    }

    /// `"{s}"` of a `string` `s`: `s`.
    fn interpolation(&self, id: Id<Expr>, parts: &[Part]) -> Option<Shorter> {
        let mut values = Vec::new();
        for part in parts {
            match part {
                Part::Text(t) => match &self.ast.exprs[*t] {
                    Expr::Str(s) if s.is_empty() => {}
                    _ => return None,
                },
                Part::Value(v) => values.push(*v),
            }
        }
        let [value] = values[..] else {
            return None;
        };
        let text = self.typed.table.text;
        let plain = |e: Id<Expr>| {
            self.typed.is_checked_expr(e) && self.typed.expr(e) == text && !self.typed.is_wrapped(e)
        };
        if !plain(id)
            || !plain(value)
            || !self.is_postfix(value)
            || self.typed.conversion(id).is_some()
        {
            return None;
        }
        let (whole, inner) = (self.span(id), self.outer(value));
        let written = whole.get_text();
        let value_text = inner.get_text();
        let inside = written.strip_prefix("\"{")?.strip_suffix("}\"")?;
        if !same_file(&[whole, &inner]) || inside.trim() != &*value_text {
            return None;
        }
        Some(Shorter {
            kind: ShorterKind::NeedlessInterpolation,
            at: whole.clone(),
            message: msg![
                code(written.to_string()),
                " can be written ",
                code(value_text.to_string()),
            ],
            label: msg!["it's a ", code("string"), " already"],
            fix: Some((
                msg!["write ", code(value_text.to_string()), " alone"],
                vec![(whole.clone(), value_text.to_string())],
            )),
        })
    }

    /// `let mut x = 0` straight before an `if` each branch of which ends setting `x`, which
    /// nothing else there reads: `let mut x = if c { 1 } else { 2 }`.
    fn set_by_if(&self, stmts: &[Id<Stmt>], value: Option<Id<Expr>>) -> Vec<Shorter> {
        let mut found = Vec::new();
        for (i, &stmt) in stmts.iter().enumerate() {
            let next = match stmts.get(i + 1) {
                Some(&s) => match &self.ast.stmts[s] {
                    Stmt::If { .. } => Some(Child::Stmt(s)),
                    Stmt::Expr(e) => Some(Child::Expr(*e)),
                    _ => None,
                },
                None => value.map(Child::Expr),
            };
            if let Some(next) = next {
                found.extend(self.set_by_if_at(stmt, next));
            }
        }
        found
    }

    fn set_by_if_at(&self, stmt: Id<Stmt>, next: Child) -> Option<Shorter> {
        let Stmt::Let {
            name,
            mutable: true,
            ty,
            value,
        } = &self.ast.stmts[stmt]
        else {
            return None;
        };
        let def = *self.locals.get(&stmt)?;
        let let_span = self.ast.stmts.span(stmt);
        let if_span = match next {
            Child::Stmt(s) => self.ast.stmts.span(s),
            Child::Expr(e) => self.span(e),
        };
        if !starts_with_word(&let_span.get_text(), "let")
            || !starts_with_word(&if_span.get_text(), "if")
            || !same_file(&[let_span, if_span, &self.outer(*value)])
        {
            return None;
        }
        if !self.no_effect(*value) {
            return None;
        }
        let mut sets = Vec::new();
        if !self.branches_set(next, def, &mut sets) {
            return None;
        }
        // Nothing else in the `if` names it.
        let (start, stop) = (if_span.start_offset, end(if_span));
        let named = (self.ast.exprs.iter())
            .filter(|&(e, _)| mine(self.ast, e) && self.names.expr(e) == Some(def))
            .filter(|&(e, _)| {
                let at = self.span(e);
                at.source.identifier() == if_span.source.identifier()
                    && at.start_offset >= start
                    && end(at) <= stop
            })
            .count();
        if named != sets.len() {
            return None;
        }
        let text = let_span.source.content();
        let value_span = self.outer(*value);
        if !text
            .get(end(&value_span)..start)?
            .trim()
            .trim_start_matches(';')
            .trim()
            .is_empty()
        {
            return None;
        }
        let x_ty = self.typed.try_local(def)?;
        // A number written out takes its type from where it's used: written as the `if`'s
        // value, it's an `i32` unless the variable says otherwise.
        let mut annotation = String::new();
        let untyped = |e: Id<Expr>| {
            matches!(
                self.ast.exprs[e],
                Expr::Int(_) | Expr::Float(_) | Expr::None | Expr::Array(_) | Expr::Neg(_)
            ) && !self.ast.typed_numbers.contains(&e)
        };
        let whole_numbers = |e: Id<Expr>| match &self.ast.exprs[e] {
            Expr::Int(_) => true,
            Expr::Neg(n) => matches!(self.ast.exprs[*n], Expr::Int(_)),
            _ => !untyped(e),
        };
        if ty.is_none() && sets.iter().any(|&(_, v)| untyped(v)) {
            let shown = self.typed.display(x_ty, self.names);
            match self.typed.ty(x_ty) {
                Ty::Int(_) if shown == "i32" && sets.iter().all(|&(_, v)| whole_numbers(v)) => {}
                Ty::Int(_) | Ty::Float(_) => annotation = format!(": {shown}"),
                _ => return None,
            }
        }
        let source = let_span.source.clone();
        let at = |range: std::ops::Range<usize>| Span::from_range(range, source.clone());
        // One edit from the name on: an editor shows a change over several lines alone.
        let name_end = end(&name.span);
        let kept = text.get(name_end..value_span.start_offset)?;
        let mut edits = vec![(at(name_end..start), format!("{annotation}{kept}"))];
        for &(assign, set) in &sets {
            let (assign_span, set_span) = (self.span(assign), self.outer(set));
            let target = Span::from_range(
                assign_span.start_offset..set_span.start_offset,
                source.clone(),
            );
            let Expr::Assign { target: t, .. } = &self.ast.exprs[assign] else {
                return None;
            };
            let between = text.get(end(self.span(*t))..set_span.start_offset)?.trim();
            if between != "=" {
                return None;
            }
            edits.push((target, String::new()));
            // `x = 1;` leaves its `;`, which would make the branch give nothing.
            let after = &text[end(assign_span)..];
            let trimmed = after.trim_start();
            let gap = after.len() - trimmed.len();
            if let Some(rest) = trimmed.strip_prefix(';') {
                let semicolon = end(assign_span) + gap;
                edits.push((at(semicolon..semicolon + 1), String::new()));
                if !rest.trim_start().starts_with('}') {
                    return None;
                }
            } else if !trimmed.starts_with('}') {
                return None;
            }
        }
        let n = name.name.to_string();
        Some(Shorter {
            kind: ShorterKind::SetByIf,
            at: name.span.clone(),
            message: msg![
                code(n.clone()),
                " can be written ",
                code(format!("let {n} = if …"))
            ],
            label: msg!["each branch of the ", code("if"), " after it sets it"],
            fix: Some((msg!["write ", code(format!("let {n} = if …"))], edits)),
        })
    }

    /// Whether leaving `expr` out changes nothing: a literal, or a variable.
    fn no_effect(&self, expr: Id<Expr>) -> bool {
        match &self.ast.exprs[expr] {
            Expr::Int(_)
            | Expr::Float(_)
            | Expr::Bool(_)
            | Expr::Char(_)
            | Expr::Str(_)
            | Expr::None
            | Expr::Var(_) => true,
            Expr::Neg(e) | Expr::Cast { value: e, .. } => self.no_effect(*e),
            Expr::Array(items) => items.iter().all(|&e| self.no_effect(e)),
            _ => false,
        }
    }

    /// Each branch of `node`, an `if`, ends setting `def`, and has an `else`: each `x = v`
    /// and its `v` go in `sets`.
    fn branches_set(&self, node: Child, def: DefId, sets: &mut Vec<(Id<Expr>, Id<Expr>)>) -> bool {
        let last_set = |stmts: &[Id<Stmt>], value: Option<Id<Expr>>| {
            let last = match value {
                Some(v) => v,
                None => match stmts.last().map(|&s| &self.ast.stmts[s]) {
                    Some(Stmt::Expr(e)) => *e,
                    _ => return None,
                },
            };
            match &self.ast.exprs[last] {
                Expr::Assign { target, value } if self.names.expr(*target) == Some(def) => {
                    matches!(self.ast.exprs[*target], Expr::Var(_)).then_some((last, *value))
                }
                _ => None,
            }
        };
        match node {
            Child::Stmt(s) => {
                let Stmt::If {
                    then,
                    otherwise: Some(otherwise),
                    ..
                } = &self.ast.stmts[s]
                else {
                    return false;
                };
                let Some(set) = last_set(then, None) else {
                    return false;
                };
                sets.push(set);
                // `else if`.
                if let [inner] = otherwise[..]
                    && matches!(self.ast.stmts[inner], Stmt::If { .. })
                    && starts_with_word(&self.ast.stmts.span(inner).get_text(), "if")
                {
                    return self.branches_set(Child::Stmt(inner), def, sets);
                }
                match last_set(otherwise, None) {
                    Some(set) => {
                        sets.push(set);
                        true
                    }
                    None => false,
                }
            }
            Child::Expr(e) => {
                let Expr::Conditional {
                    then, otherwise, ..
                } = &self.ast.exprs[e]
                else {
                    return false;
                };
                let branch = |b: Id<Expr>| match &self.ast.exprs[b] {
                    Expr::Block { stmts, value } => last_set(stmts, *value),
                    _ => None,
                };
                let Some(set) = branch(*then) else {
                    return false;
                };
                sets.push(set);
                if matches!(self.ast.exprs[*otherwise], Expr::Conditional { .. }) {
                    return self.branches_set(Child::Expr(*otherwise), def, sets);
                }
                match branch(*otherwise) {
                    Some(set) => {
                        sets.push(set);
                        true
                    }
                    None => false,
                }
            }
        }
    }

    /// `impl Copy for Point {}` of a struct or enum of the program's own: `@Copy` above it,
    /// which gives the same impl.
    fn copy_attributes(&self) -> Vec<Shorter> {
        let Some(copy) = self.names.lang(som_lang::LangTrait::Copy) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for (_, i) in self.names.impls.iter_with_ids() {
            if i.trait_ != Some(copy) || !mine(self.ast, i.module) {
                continue;
            }
            found.extend(self.copy_attribute(i));
        }
        found
    }

    /// `impl Copy for Image` of `struct Image<T>`: its parameters are the struct's, in
    /// order and with the same bounds, so it asks nothing of them that `@Copy` wouldn't.
    fn same_generics(&self, imp: &som_ast::Impl, strukt: &som_ast::Struct) -> bool {
        let text = |id| self.ast.types.span(id).get_text().to_string();
        let bounds = |g: &som_ast::Generic| -> Vec<String> {
            g.bounds
                .iter()
                .map(|b| b.span.get_text().to_string())
                .collect()
        };
        imp.generics.len() == strukt.generics.len()
            && imp.target_args.len() == strukt.generics.len()
            && (imp
                .generics
                .iter()
                .zip(&strukt.generics)
                .zip(&imp.target_args))
            .all(|((mine, theirs), &arg)| {
                mine.name.name == theirs.name.name
                    && mine.signature.is_none()
                    && theirs.signature.is_none()
                    && mine.ty.map(text) == theirs.ty.map(text)
                    && bounds(mine) == bounds(theirs)
                    && matches!(&self.ast.types[arg], TypeExpr::Named { path, args }
                            if args.is_empty() && path.segments.len() == 1
                                && path.segments[0].name == mine.name.name)
            })
    }

    fn copy_attribute(&self, i: &som_resolve::ImplDef) -> Option<Shorter> {
        let Some(Item::Impl(imp)) = self.ast.modules[i.module].items.get(i.item) else {
            return None;
        };
        let DefKind::Struct(s) = self.names.def(i.owner?).kind else {
            return None;
        };
        let strukt = &self.ast.structs[s];
        let plain = imp.methods.is_empty()
            && imp.consts.is_empty()
            && imp.types.is_empty()
            && imp.uses.is_empty()
            && imp.target_ty.is_none()
            && self.same_generics(imp, strukt)
            && imp.attribute.is_none()
            && !imp.optional
            && i.blanket.is_none()
            && mine(self.ast, s)
            && !strukt.copy
            && !strukt.handle
            && !strukt.attributes.iter().any(|a| &*a.name.name == "Copy");
        if !plain {
            return None;
        }
        // `@Copy` asks it of every field; an `impl` of its own doesn't, of a `*` say.
        let copy = i.trait_?;
        let fields_copy = (self.typed.fields(s).iter()).all(|&field| {
            som_typeck::traits::field_has_trait(&self.typed.impls, &self.typed.table, copy, field)
        });
        if !fields_copy {
            return None;
        }
        let (path, _) = imp.trait_.as_ref()?;
        let first = path.segments.first()?;
        let text = imp.close.source.content();
        let start = text[..first.span.start_offset].rfind("impl")?;
        if !starts_with_word(&text[start..], "impl")
            || text[start..first.span.start_offset].contains(['{', '}', ';'])
            || !same_file(&[&first.span, &imp.close])
        {
            return None;
        }
        // Nothing between its braces.
        let open = start + text[start..].find('{')?;
        if !text.get(open + 1..end(&imp.close) - 1)?.trim().is_empty() {
            return None;
        }
        let whole = Span::from_range(start..end(&imp.close), imp.close.source.clone());
        let removed = with_blank_line(&crate::unused::whole_lines(&whole));
        // `@Copy` joins the attributes above it, or goes on a line of its own.
        let name = &strukt.name.span;
        let decl = name.source.content();
        let line_start = decl[..name.start_offset].rfind('\n').map_or(0, |n| n + 1);
        let indent = indent_of(decl, name.start_offset);
        let on_line = line_start + indent.len();
        let above = decl[..line_start.saturating_sub(1)]
            .rfind('\n')
            .map_or(0, |n| n + 1);
        let above_line = &decl[above..line_start.saturating_sub(1).max(above)];
        let attributes_only = |line: &str| {
            let line = line.trim();
            !line.is_empty()
                && line.split_whitespace().all(|word| {
                    word.strip_prefix('@').is_some_and(|w| {
                        !w.is_empty() && w.chars().all(|c| c.is_alphanumeric() || c == '_')
                    })
                })
        };
        let source = name.source.clone();
        let added = if decl[on_line..].starts_with('@') {
            (
                Span::from_range(on_line + 1..on_line + 1, source),
                "Copy @".to_string(),
            )
        } else if line_start > 0 && attributes_only(above_line) {
            // After its `@`: an edit at the line's start could meet one ending there.
            let at = above + indent_of(decl, above).len() + 1;
            (Span::from_range(at..at, source), "Copy @".to_string())
        } else {
            (
                Span::from_range(line_start..line_start, source),
                format!("{indent}@Copy\n"),
            )
        };
        let n = strukt.name.name.to_string();
        Some(Shorter {
            kind: ShorterKind::CopyAttribute,
            at: Span::from_range(
                start..text[..open].trim_end().len(),
                imp.close.source.clone(),
            ),
            message: msg![
                "this ",
                code("impl"),
                " can be written ",
                code("@Copy"),
                " above ",
                code(n.clone())
            ],
            label: msg![code("@Copy"), " gives the same"],
            fix: Some((
                msg!["write ", code("@Copy"), " above ", code(n)],
                vec![(removed, String::new()), added],
            )),
        })
    }

    /// `impl Drop for T { fn drop(&mut self) {} }`: nothing's done that wouldn't be without it.
    fn empty_drops(&self) -> Vec<Shorter> {
        let Some(drop) = self.names.lang(som_lang::LangTrait::Drop) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for (_, i) in self.names.impls.iter_with_ids() {
            if i.trait_ != Some(drop) || !mine(self.ast, i.module) {
                continue;
            }
            let Some(Item::Impl(imp)) = self.ast.modules[i.module].items.get(i.item) else {
                continue;
            };
            let [method] = imp.methods[..] else {
                continue;
            };
            let Some(body) = self.ast.funcs[method].body else {
                continue;
            };
            let empty = matches!(&self.ast.exprs[body], Expr::Block { stmts, value: None } if stmts.is_empty());
            let Some((path, _)) = &imp.trait_ else {
                continue;
            };
            let Some(first) = path.segments.first() else {
                continue;
            };
            let body_text = self.span(body).get_text();
            if !empty
                || !imp.consts.is_empty()
                || !imp.types.is_empty()
                || !imp.uses.is_empty()
                || imp.attribute.is_some()
                || imp.optional
                || body_text
                    .trim_start_matches('{')
                    .trim_end_matches('}')
                    .trim()
                    != ""
                || !same_file(&[&first.span, &imp.close])
            {
                continue;
            }
            let text = imp.close.source.content();
            let Some(start) = text[..first.span.start_offset].rfind("impl") else {
                continue;
            };
            let header = &text[start..first.span.start_offset];
            if header.contains(['{', '}', ';']) {
                continue;
            }
            let whole = Span::from_range(start..end(&imp.close), imp.close.source.clone());
            let open = text[start..]
                .find('{')
                .map_or(end(&first.span), |n| start + n);
            found.push(Shorter {
                kind: ShorterKind::EmptyDrop,
                at: Span::from_range(
                    start..text[..open].trim_end().len(),
                    imp.close.source.clone(),
                ),
                message: msg!["this ", code("Drop"), " isn't needed"],
                label: msg!["its ", code("drop"), " is empty"],
                fix: Some((
                    msg!["remove it"],
                    vec![(
                        with_blank_line(&crate::unused::whole_lines(&whole)),
                        String::new(),
                    )],
                )),
            });
        }
        found
    }
}

fn end(span: &Span) -> usize {
    span.start_offset + span.length
}

fn same_file(spans: &[&Span]) -> bool {
    spans
        .windows(2)
        .all(|w| w[0].source.identifier() == w[1].source.identifier())
}

/// Whether `text` starts with the word `word`, not a longer one.
fn starts_with_word(text: &str, word: &str) -> bool {
    text.strip_prefix(word)
        .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
}

/// Whether `text` has the word `word` in it.
fn has_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|w| w == word)
}

/// The spaces before what's at `offset`, on its line.
fn indent_of(text: &str, offset: usize) -> &str {
    let line_start = text[..offset].rfind('\n').map_or(0, |n| n + 1);
    let line = &text[line_start..];
    &line[..line.len() - line.trim_start().len()]
}

/// `span`, whole lines, and the blank line before it if there's one after it too (or it ends
/// the file): so taking it out leaves one blank line, not two.
fn with_blank_line(span: &Span) -> Span {
    let text = span.source.content();
    let (start, stop) = (span.start_offset, end(span));
    let blank_before = text[..start].ends_with("\n\n");
    let rest = &text[stop..];
    let blank_after =
        rest.is_empty() || rest.split('\n').next().is_some_and(|l| l.trim().is_empty());
    match (start == 0, blank_before && blank_after) {
        (_, true) => Span::from_range(start - 1..stop, span.source.clone()),
        // At the start of the file: the blank line after it.
        (true, false) if !rest.is_empty() && blank_after => {
            let line = rest.find('\n').map_or(rest.len(), |n| n + 1);
            Span::from_range(start..stop + line, span.source.clone())
        }
        _ => span.clone(),
    }
}

/// Whether `.x` can start right after `before`: not where it would be read as a field of
/// what's before it, `if .full .grow()`, nor as `...` after `0..`. After a new line it
/// starts a statement, or follows an operator.
fn dot_can_start(before: &str) -> bool {
    let line = &before[before.rfind('\n').map_or(0, |n| n + 1)..];
    let trimmed = line.trim_end();
    let Some(last) = trimmed.chars().next_back() else {
        return true;
    };
    if last.is_alphanumeric() || last == '_' {
        let word_start = trimmed
            .rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
            .map_or(0, |n| n + 1);
        return matches!(
            &trimmed[word_start..],
            "return" | "in" | "else" | "if" | "while" | "match" | "and" | "or" | "mut" | "fail"
        ) && trimmed.len() < line.len();
    }
    !matches!(last, '.' | ')' | ']' | '}' | '"' | '\'' | '?')
}

/// What an item of `xs` is called in a loop over it: `xs` without its `s`, unless the
/// loop's `body` already uses that name.
fn element_name(xs: &str, body: &str, index: &str) -> String {
    let last = xs.rsplit('.').next().unwrap_or(xs);
    let single = last
        .strip_suffix('s')
        .filter(|s| s.len() > 1 && s.chars().all(|c| c.is_alphanumeric() || c == '_'));
    [single, Some("item"), Some("value")]
        .into_iter()
        .flatten()
        .find(|name| *name != index && !has_word(body, name) && !has_word(xs, name))
        .unwrap_or("item")
        .to_string()
}
