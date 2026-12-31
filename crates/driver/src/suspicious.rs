//! Code that very likely doesn't do what it reads like, in the program's own files: a loop
//! that never goes round, an integer division converted to a float after its fraction is
//! gone, a comparison with NaN, a `///` comment that documents nothing, and arithmetic whose
//! result doesn't depend on its value. Each is a warning, said when compiling; none has one
//! obvious rewrite, so none has a fix.

use std::collections::HashSet;

use som_ast::{Ast, BinOp, Child, Expr, Id, Span, Stmt};
use som_base::message::code;
use som_base::{Diagnostic, Label, msg};
use som_resolve::{DefKind, Names};
use som_typeck::{Ty, Typed};

#[derive(Clone, Debug)]
pub struct Suspicious {
    pub kind: SuspiciousKind,
    /// What it's about.
    pub span: Span,
    /// Where else to look, and what's said there.
    pub also: Option<(Span, String)>,
    /// What's written, or what it gives, for the message.
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SuspiciousKind {
    /// `for x in xs { return x }`: every way through the body leaves on the first pass.
    LoopNeverRepeats,
    /// `(a / b) as f64` of integers: the fraction is gone before it's converted.
    IntegerDivisionConverted,
    /// `x == 0.0 / 0.0`: never true.
    ComparedWithNan,
    /// `x != 0.0 / 0.0`: always true.
    ComparedWithNanUnequal,
    /// A `///` comment above a statement, or at the end of a block or the file.
    StrayDocComment,
    /// `x & 0`, `x * 0`, `x % 1`, `x | ~0`, `x ^ x`: the same whatever `x` is.
    FixedResult,
}

impl Suspicious {
    pub fn to_diagnostic(&self) -> Diagnostic {
        let at = self.span.clone();
        let text = code(self.text.clone());
        let d = match self.kind {
            SuspiciousKind::LoopNeverRepeats => {
                let hint = match self.text.as_str() {
                    "for" => msg![
                        "if the first element is what's wanted, ",
                        code(".first()"),
                        " gives it; if it should leave only sometimes, an ",
                        code("if"),
                        " is missing"
                    ],
                    "while" => msg![
                        "if it's meant to run at most once, it's an ",
                        code("if"),
                        "; if it should leave only sometimes, an ",
                        code("if"),
                        " is missing"
                    ],
                    _ => msg![
                        "if it should leave only sometimes, an ",
                        code("if"),
                        " is missing; if it's meant to run once, it isn't a loop"
                    ],
                };
                Diagnostic::warning(msg!["this ", text, " never goes round a second time"])
                    .with_label(Label::primary(
                        at,
                        "every way through its body leaves on the first pass",
                    ))
                    .with_advice(hint)
            }
            SuspiciousKind::IntegerDivisionConverted => {
                Diagnostic::warning("this divides integers, then converts what's left")
                    .with_label(Label::primary(
                        at,
                        "an integer division: the fraction is gone before the conversion",
                    ))
                    .with_advice(msg![
                        "to keep the fraction, convert before dividing: ",
                        text
                    ])
            }
            SuspiciousKind::ComparedWithNan => {
                Diagnostic::warning("a comparison with NaN is never true")
                    .with_label(Label::primary(at, "NaN equals nothing, itself included"))
                    .with_reason(msg![
                        "a NaN is never equal to, less or more than anything: ",
                        code("x != x"),
                        " is true only of a NaN"
                    ])
            }
            SuspiciousKind::ComparedWithNanUnequal => {
                Diagnostic::warning("a comparison with NaN is always true")
                    .with_label(Label::primary(at, "NaN equals nothing, itself included"))
                    .with_reason(msg![code("x != x"), " is true only of a NaN"])
            }
            SuspiciousKind::StrayDocComment => {
                Diagnostic::warning("this doc comment documents nothing")
                    .with_label(Label::primary(
                        at,
                        "nothing after it takes it as its documentation",
                    ))
                    .with_reason(msg![
                        "a ",
                        code("///"),
                        " comment says what the item right below it is; an ordinary comment is ",
                        code("//")
                    ])
            }
            SuspiciousKind::FixedResult => {
                // An unsigned `x | ~0`: its value depends on the type's width.
                let message = match self.text.is_empty() {
                    true => msg!["this always has every bit set"],
                    false => msg!["this is always ", text],
                };
                Diagnostic::warning(message)
                    .with_label(Label::primary(at, "it's the same whatever the value is"))
            }
        };
        match &self.also {
            Some((span, label)) => d.with_label(Label::secondary(span.clone(), label.clone())),
            None => d,
        }
    }
}

/// Everything in the program's own code that likely doesn't do what it reads like, in the
/// order it's written.
pub(crate) fn find(ast: &Ast, names: &Names, typed: &Typed) -> Vec<Suspicious> {
    let mut found = Vec::new();
    loops(ast, typed, &mut found);
    // `k % w` and `k / w` together are a column and a row: the row is meant whole.
    let remainders: HashSet<(String, String)> = (ast.exprs.iter())
        .filter(|(id, _)| id.unit() == ast.unit)
        .filter_map(|(_, expr)| match expr {
            Expr::Binary {
                op: BinOp::Modulo,
                lhs,
                rhs,
            } => Some(written(ast, *lhs, *rhs)),
            _ => None,
        })
        .collect();
    for (id, expr) in ast.exprs.iter() {
        if id.unit() != ast.unit || !typed.is_checked_expr(id) {
            continue;
        }
        match expr {
            Expr::Cast { value, .. } => {
                division_converted(ast, names, typed, id, *value, &remainders, &mut found)
            }
            Expr::Binary { op, lhs, rhs } => {
                nan_compared(ast, names, typed, *op, *lhs, *rhs, &mut found);
                fixed_result(ast, names, typed, id, *op, *lhs, *rhs, &mut found);
            }
            _ => {}
        }
    }
    found.extend(
        som_parser::stray_docs(ast)
            .into_iter()
            .map(|span| Suspicious {
                kind: SuspiciousKind::StrayDocComment,
                span,
                also: None,
                text: String::new(),
            }),
    );
    // Not in the copies of a library's code made for the program's types.
    let files: HashSet<&str> = (ast.modules.iter_with_ids())
        .filter(|(m, _)| m.unit() == ast.unit)
        .flat_map(|(_, module)| module.files.iter().map(|f| f.identifier()))
        .collect();
    found.retain(|s| s.span.length > 0 && files.contains(s.span.source.identifier()));
    let mut seen = HashSet::new();
    found.retain(|s| seen.insert((s.kind, key(&s.span))));
    found.sort_by_key(|s| key(&s.span));
    found
}

fn key(span: &Span) -> (String, usize) {
    (span.source.identifier().to_string(), span.start_offset)
}

/// `(a + b)` is `a + b`: parentheses leave no node, but a block with only a value is one.
fn inner(ast: &Ast, mut expr: Id<Expr>) -> Id<Expr> {
    while let Expr::Block {
        stmts,
        value: Some(value),
    } = &ast.exprs[expr]
        && stmts.is_empty()
    {
        expr = *value;
    }
    expr
}

/// `for`, `while` and `loop`s whose every way through leaves on the first pass, with no
/// `continue` anywhere in them.
fn loops(ast: &Ast, typed: &Typed, found: &mut Vec<Suspicious>) {
    for (id, stmt) in ast.stmts.iter() {
        if id.unit() != ast.unit {
            continue;
        }
        let (keyword, body) = match stmt {
            Stmt::For { body, .. } => ("for", body),
            Stmt::While { body, .. } => ("while", body),
            Stmt::Loop { body } => ("loop", body),
            _ => continue,
        };
        let Some(leaving) = body.iter().position(|&s| stmt_leaves(ast, typed, s)) else {
            continue;
        };
        if body.iter().any(|&s| continues(ast, Child::Stmt(s))) {
            continue;
        }
        let span = ast.stmts.span(id);
        if !span.get_text().starts_with(keyword) {
            continue;
        }
        let at = Span::from_range(
            span.start_offset..span.start_offset + keyword.len(),
            span.source.clone(),
        );
        let leaves = ast.stmts.span(body[leaving]).clone();
        let also = (leaves.source.identifier() == span.source.identifier())
            .then(|| (leaves, "it leaves here, whatever happens".to_string()));
        found.push(Suspicious {
            kind: SuspiciousKind::LoopNeverRepeats,
            span: at,
            also,
            text: keyword.into(),
        });
    }
}

/// Whether running `stmt` always leaves the loop it's in, or the function: a `continue`
/// doesn't, and a loop inside isn't looked into.
fn stmt_leaves(ast: &Ast, typed: &Typed, stmt: Id<Stmt>) -> bool {
    let list = |stmts: &[Id<Stmt>]| stmts.iter().any(|&s| stmt_leaves(ast, typed, s));
    match &ast.stmts[stmt] {
        Stmt::Return(_) | Stmt::Break(_) => true,
        // `@if WINDOWS { return … }` leaves only on the systems whose branch it is.
        Stmt::If {
            then, otherwise, ..
        } => match typed
            .settled_if(stmt)
            .filter(|_| !ast.decided.contains_key(&stmt))
        {
            Some(true) => list(then),
            Some(false) => otherwise.as_deref().is_some_and(list),
            None => list(then) && otherwise.as_deref().is_some_and(list),
        },
        Stmt::Expr(expr) => expr_leaves(ast, typed, *expr),
        _ => false,
    }
}

fn expr_leaves(ast: &Ast, typed: &Typed, expr: Id<Expr>) -> bool {
    if let Some(copy) = typed.chosen_match(expr) {
        return expr_leaves(ast, typed, copy);
    }
    match &ast.exprs[expr] {
        Expr::Impossible | Expr::Builtin | Expr::Raise(_) => true,
        Expr::Call { .. } | Expr::MethodCall { .. } => typed.never_returns(expr),
        Expr::Block { stmts, value } => {
            stmts.iter().any(|&s| stmt_leaves(ast, typed, s))
                || value.is_some_and(|v| expr_leaves(ast, typed, v))
        }
        Expr::Match { arms, .. } => {
            !arms.is_empty() && arms.iter().all(|arm| expr_leaves(ast, typed, arm.body))
        }
        Expr::Conditional {
            then, otherwise, ..
        } => expr_leaves(ast, typed, *then) && expr_leaves(ast, typed, *otherwise),
        _ => false,
    }
}

/// Whether there's a `continue` anywhere in `child`, even one for a loop inside it.
fn continues(ast: &Ast, child: Child) -> bool {
    let mut found = false;
    match child {
        Child::Stmt(stmt) => match &ast.stmts[stmt] {
            Stmt::Continue(_) => return true,
            other => other.for_each_child(|c| found |= continues(ast, c)),
        },
        Child::Expr(expr) => ast.exprs[expr].for_each_child(|c| found |= continues(ast, c)),
    }
    found
}

/// `a` and `b` of `a % b` or `a / b`, as written.
fn written(ast: &Ast, a: Id<Expr>, b: Id<Expr>) -> (String, String) {
    let text = |e: Id<Expr>| {
        let text = ast.exprs.span(inner(ast, e)).get_text();
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    (text(a), text(b))
}

/// `(total / count) as f64`, of integers. Not by a number or constant, `(w / 2) as f32`, which
/// is often meant whole, nor a row beside its column, `k / w` where `k % w` is worked out too.
#[allow(clippy::too_many_arguments)]
fn division_converted(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    cast: Id<Expr>,
    value: Id<Expr>,
    remainders: &HashSet<(String, String)>,
    found: &mut Vec<Suspicious>,
) {
    if ast.typed_numbers.contains(&cast) || !matches!(typed.ty(typed.expr(cast)), Ty::Float(_)) {
        return;
    }
    let value = inner(ast, value);
    let Expr::Binary {
        op: BinOp::Divide,
        lhs,
        rhs,
    } = &ast.exprs[value]
    else {
        return;
    };
    if !matches!(typed.ty(typed.expr(value)), Ty::Int(_))
        || known(ast, names, *rhs)
        || remainders.contains(&written(ast, *lhs, *rhs))
    {
        return;
    }
    let cast_span = ast.exprs.span(cast);
    let to = cast_span.get_text();
    let Some((_, to)) = to.rsplit_once(" as ") else {
        return;
    };
    let side = |e: Id<Expr>| {
        let text = ast.exprs.span(e).get_text().to_string();
        let simple = text
            .chars()
            .all(|c| c.is_alphanumeric() || "_.".contains(c));
        match simple {
            true => format!("{text} as {}", to.trim()),
            false => format!("({text}) as {}", to.trim()),
        }
    };
    found.push(Suspicious {
        kind: SuspiciousKind::IntegerDivisionConverted,
        span: ast.exprs.span(value).clone(),
        also: None,
        text: format!("{} / {}", side(*lhs), side(*rhs)),
    });
}

/// `x == 0.0 / 0.0`, or a constant that is NaN.
#[allow(clippy::too_many_arguments)]
fn nan_compared(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    op: BinOp,
    lhs: Id<Expr>,
    rhs: Id<Expr>,
    found: &mut Vec<Suspicious>,
) {
    let kind = match op {
        BinOp::NotEquals => SuspiciousKind::ComparedWithNanUnequal,
        BinOp::Equals
        | BinOp::LessThan
        | BinOp::GreaterThan
        | BinOp::LessThanOrEqual
        | BinOp::GreaterThanOrEqual => SuspiciousKind::ComparedWithNan,
        _ => return,
    };
    let float = |e: Id<Expr>| matches!(typed.ty(typed.expr(e)), Ty::Float(_));
    if !float(lhs) || !float(rhs) {
        return;
    }
    let Some(nan) = [lhs, rhs].into_iter().find(|&e| is_nan(ast, names, e, 0)) else {
        return;
    };
    found.push(Suspicious {
        kind,
        span: ast.exprs.span(nan).clone(),
        also: None,
        text: String::new(),
    });
}

/// `0.0 / 0.0`, as written or through constants.
fn is_nan(ast: &Ast, names: &Names, expr: Id<Expr>, depth: usize) -> bool {
    if depth > 8 {
        return false;
    }
    let zero = |e: Id<Expr>| match &ast.exprs[inner(ast, e)] {
        Expr::Float(x) => *x == 0.0,
        Expr::Int(0) => true,
        Expr::Neg(e) => matches!(ast.exprs[inner(ast, *e)], Expr::Float(0.0) | Expr::Int(0)),
        _ => false,
    };
    match &ast.exprs[inner(ast, expr)] {
        Expr::Binary {
            op: BinOp::Divide,
            lhs,
            rhs,
        } => zero(*lhs) && zero(*rhs),
        Expr::Neg(e) | Expr::Cast { value: e, .. } => is_nan(ast, names, *e, depth + 1),
        Expr::Var(_) => match names.expr(inner(ast, expr)).map(|d| &names.def(d).kind) {
            Some(DefKind::Const(c)) => is_nan(ast, names, ast.consts[*c].value, depth + 1),
            _ => false,
        },
        _ => false,
    }
}

/// `x & 0`, `x * 0`, `x % 1`, `x | ~0`, `x ^ x`, of integers, where `x` isn't known while
/// compiling.
#[allow(clippy::too_many_arguments)]
fn fixed_result(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    id: Id<Expr>,
    op: BinOp,
    lhs: Id<Expr>,
    rhs: Id<Expr>,
    found: &mut Vec<Suspicious>,
) {
    let Ty::Int(int) = typed.ty(typed.expr(id)) else {
        return;
    };
    let int = *int;
    let number = |e: Id<Expr>| match &ast.exprs[inner(ast, e)] {
        Expr::Int(n) => Some(*n),
        _ => None,
    };
    let all_ones = |e: Id<Expr>| match &ast.exprs[inner(ast, e)] {
        Expr::BitNot(e) => number(*e) == Some(0),
        Expr::Int(-1) => int.is_signed(),
        Expr::Int(n) => {
            !int.is_signed() && !int.is_pointer_sized() && int.bits() < 128 && {
                *n == (1i128 << int.bits()) - 1
            }
        }
        _ => false,
    };
    // As a table laid out evenly is: `0 * STRIDE`.
    let known = |e: Id<Expr>| known(ast, names, e);
    let either =
        |test: &dyn Fn(Id<Expr>) -> bool| (test(rhs) && !known(lhs)) || (test(lhs) && !known(rhs));
    let zero = |e: Id<Expr>| number(e) == Some(0);
    let value = match op {
        BinOp::BitAnd if either(&zero) => "0".to_string(),
        BinOp::Multiply | BinOp::MultiplyWrapping | BinOp::MultiplySaturating if either(&zero) => {
            "0".to_string()
        }
        BinOp::Modulo if matches!(number(rhs), Some(1 | -1)) && !known(lhs) => "0".to_string(),
        BinOp::BitOr if either(&all_ones) => match int.is_signed() {
            true => "-1".to_string(),
            false if !int.is_pointer_sized() && int.bits() < 128 => {
                ((1i128 << int.bits()) - 1).to_string()
            }
            false => String::new(),
        },
        BinOp::BitXor if same_place(ast, names, lhs, rhs) => "0".to_string(),
        _ => return,
    };
    found.push(Suspicious {
        kind: SuspiciousKind::FixedResult,
        span: ast.exprs.span(id).clone(),
        also: None,
        text: value,
    });
}

/// Whether `a` and `b` name the same variable, or the same field of one: `x`, `p.x`.
fn same_place(ast: &Ast, names: &Names, a: Id<Expr>, b: Id<Expr>) -> bool {
    let (a, b) = (inner(ast, a), inner(ast, b));
    match (&ast.exprs[a], &ast.exprs[b]) {
        (Expr::Var(_), Expr::Var(_)) => {
            let (da, db) = (names.expr(a), names.expr(b));
            da.is_some()
                && da == db
                && matches!(
                    names.def(da.unwrap()).kind,
                    DefKind::Local(_) | DefKind::Param { .. } | DefKind::Binding(_)
                )
        }
        (
            Expr::Field {
                object: oa,
                field: fa,
            },
            Expr::Field {
                object: ob,
                field: fb,
            },
        ) => fa.name == fb.name && same_place(ast, names, *oa, *ob),
        _ => false,
    }
}

/// A number or constant, worked out while compiling: `4`, `-1`, `~0`, `STRIDE`.
fn known(ast: &Ast, names: &Names, e: Id<Expr>) -> bool {
    let e = inner(ast, e);
    match &ast.exprs[e] {
        Expr::Int(_) | Expr::Float(_) | Expr::Char(_) => true,
        Expr::BitNot(e) | Expr::Neg(e) => known(ast, names, *e),
        Expr::Var(_) => matches!(
            names.expr(e).map(|d| &names.def(d).kind),
            Some(DefKind::Const(_))
        ),
        _ => false,
    }
}
