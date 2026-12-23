//! Parentheses that change nothing about how an expression reads: `(a * b) + c`,
//! `(x as u16) << 8`, `let n = (m);`. An editor shows them faded. Whether they're needed is
//! the grammar's question: what binds tighter than what.

use std::collections::HashMap;

use som_ast::{Ast, BinOp, Child, Expr, Id, Span, Stmt};
use som_base::units::InUnit;

use crate::grammar::Precedence;

/// Binds tighter than any operator: a name, a number, a call.
const ATOM: u8 = Precedence::POSTFIX + 1;

/// What the expression in a place has to bind at least as tightly as, for it to read the same
/// without parentheses.
enum Needs {
    /// Anything: a `let`'s value, an argument, an index.
    Nothing,
    /// At least this tightly.
    AtLeast(u8),
    /// Somewhere what reads as what isn't only a matter of binding: a struct written out in a
    /// condition, a branch of `then if c else otherwise`. Left alone.
    Kept,
}

/// The parentheses of the program's own code, not its libraries', that could be left out:
/// each the whole `( … )`.
pub fn needless_parens(ast: &Ast) -> Vec<Span> {
    let mut parents: HashMap<Id<Expr>, Parent> = HashMap::new();
    for (id, expr) in ast.exprs.of_unit(ast.unit) {
        expr.for_each_child(|child| {
            if let Child::Expr(child) = child {
                parents.insert(child, Parent::Expr(id));
            }
        });
    }
    for (_, stmt) in ast.stmts.of_unit(ast.unit) {
        if let Stmt::If { condition, .. } | Stmt::While { condition, .. } = stmt {
            parents.insert(*condition, Parent::Condition);
        }
        if let Stmt::For { iterable, .. } = stmt {
            parents.insert(*iterable, Parent::Condition);
        }
    }
    // Inside a condition, a `{` not in parentheses would start the body.
    let mut in_conditions = std::collections::HashSet::new();
    let mut roots: Vec<Id<Expr>> = (parents.iter())
        .filter(|(_, parent)| matches!(parent, Parent::Condition))
        .map(|(&id, _)| id)
        .collect();
    for (_, expr) in ast.exprs.of_unit(ast.unit) {
        match expr {
            Expr::Conditional { condition, .. } => roots.push(*condition),
            Expr::Match { scrutinee, .. } => roots.push(*scrutinee),
            _ => {}
        }
    }
    while let Some(id) = roots.pop() {
        if in_conditions.insert(id) {
            ast.exprs[id].for_each_child(|child| {
                if let Child::Expr(child) = child {
                    roots.push(child);
                }
            });
        }
    }
    let mut needless = Vec::new();
    for (&id, groups) in &ast.parens {
        if id.in_unit() != ast.unit {
            continue;
        }
        // `((x))`: only one pair could be needed, the innermost.
        let outer = groups.iter().skip(1).cloned();
        let needs = match parents.get(&id) {
            _ if in_conditions.contains(&id) && matches!(in_condition(&groups[0]), Needs::Kept) => {
                Needs::Kept
            }
            Some(&Parent::Expr(parent)) => needs(ast, parent, id),
            Some(Parent::Condition) => Needs::Nothing,
            None => Needs::Nothing,
        };
        // `(a⏎ - b)`: without them, the line would end it.
        let multiline = groups[0].get_text().contains('\n');
        let innermost_needless = !multiline && match needs {
            Needs::Nothing => true,
            Needs::AtLeast(level) => binds(ast, id) >= level,
            Needs::Kept => false,
        };
        // `0..(.len)` isn't `0...len`: kept where what's either side would run together.
        let apart = |group: &Span| {
            let text = group.source.content();
            let end = group.start_offset + group.length;
            paren_replacement(text, group.start_offset).is_some()
                && paren_replacement(text, end - 1).is_some()
        };
        needless.extend(outer.filter(apart));
        if innermost_needless && apart(&groups[0]) {
            needless.push(groups[0].clone());
        }
    }
    needless.sort_by_key(|s| (s.source.identifier().to_string(), s.start_offset));
    needless
}

enum Parent {
    Expr(Id<Expr>),
    /// An `if`'s or `while`'s condition, or what a `for` goes through: a `{` there starts the
    /// body.
    Condition,
}

fn in_condition(group: &Span) -> Needs {
    match group.get_text().contains('{') {
        true => Needs::Kept,
        false => Needs::Nothing,
    }
}

/// What `child`, in `parent`, has to bind at least as tightly as.
fn needs(ast: &Ast, parent: Id<Expr>, child: Id<Expr>) -> Needs {
    let at_least = Needs::AtLeast;
    match &ast.exprs[parent] {
        // `(a == b) == equal`: a comparison of a comparison reads clearer kept apart.
        Expr::Binary { op, .. }
            if op.is_comparison()
                && matches!(ast.exprs[child], Expr::Binary { op, .. } if op.is_comparison()) =>
        {
            Needs::Kept
        }
        Expr::Binary { op, lhs, .. } => {
            let level = level(*op);
            let comparison = op.is_comparison() && !matches!(op, BinOp::Equals | BinOp::NotEquals);
            // Left to right: `a - b - c` is `(a - b) - c`, so only the left can be as loose.
            match *lhs == child && !comparison {
                true => at_least(level),
                false => at_least(level + 1),
            }
        }
        Expr::Cast { .. } | Expr::TryCast { .. } => at_least(Precedence::AS),
        // `-(-x)` isn't `--x`.
        Expr::Not(_) | Expr::Each(_) | Expr::Neg(_) | Expr::BitNot(_) | Expr::Borrow { .. } | Expr::Deref(_) => {
            at_least(ATOM)
        }
        // `(5).abs()` isn't `5.abs()`, which starts a number.
        Expr::Field { object: of, .. }
        | Expr::Index { object: of, .. }
        | Expr::MethodCall { receiver: of, .. }
        | Expr::CallValue { callee: of, .. }
            if *of == child =>
        {
            match ast.exprs[child] {
                Expr::Int(_) | Expr::Float(_) => Needs::Kept,
                _ => at_least(ATOM),
            }
        }
        Expr::Propagate(_) => at_least(ATOM),
        Expr::Range { start, .. } => match *start == Some(child) {
            true => at_least(Precedence::RANGE),
            false => at_least(Precedence::RANGE + 1),
        },
        Expr::Fallback { optional, .. } => match *optional == child {
            true => at_least(Precedence::FALLBACK + 1),
            false => at_least(Precedence::FALLBACK),
        },
        Expr::Assign { target, .. } if *target == child => at_least(ATOM),
        Expr::Conditional { .. } | Expr::Recover { .. } | Expr::Closure { .. } => Needs::Kept,
        _ => Needs::Nothing,
    }
}

/// How tightly `expr` binds as written: an operator's level, or an atom's.
fn binds(ast: &Ast, expr: Id<Expr>) -> u8 {
    match &ast.exprs[expr] {
        Expr::Binary { op, .. } => level(*op),
        Expr::Cast { .. } | Expr::TryCast { .. } => Precedence::AS,
        Expr::Not(_) | Expr::Each(_) | Expr::Neg(_) | Expr::BitNot(_) | Expr::Borrow { .. } | Expr::Deref(_) => {
            Precedence::UNARY
        }
        Expr::Range { .. } => Precedence::RANGE,
        Expr::Fallback { .. } => Precedence::FALLBACK,
        Expr::Assign { .. }
        | Expr::Conditional { .. }
        | Expr::Recover { .. }
        | Expr::Closure { .. }
        | Expr::Match { .. }
        | Expr::Block { .. }
        | Expr::Fail(_)
        | Expr::Raise(_) => Precedence::ASSIGNMENT,
        Expr::Call { .. }
        | Expr::CallValue { .. }
        | Expr::MethodCall { .. }
        | Expr::Field { .. }
        | Expr::Index { .. }
        | Expr::Propagate(_) => Precedence::POSTFIX,
        _ => ATOM,
    }
}

fn level(op: BinOp) -> u8 {
    match op.plain() {
        BinOp::Or => Precedence::OR,
        BinOp::And => Precedence::AND,
        BinOp::Equals | BinOp::NotEquals => Precedence::EQUALITY,
        BinOp::LessThan
        | BinOp::GreaterThan
        | BinOp::LessThanOrEqual
        | BinOp::GreaterThanOrEqual => Precedence::COMPARISON,
        BinOp::BitOr => Precedence::BIT_OR,
        BinOp::BitXor => Precedence::BIT_XOR,
        BinOp::BitAnd => Precedence::BIT_AND,
        BinOp::ShiftLeft | BinOp::ShiftRight => Precedence::SHIFT,
        BinOp::Add | BinOp::Subtract => Precedence::ADDITIVE,
        BinOp::Multiply | BinOp::Divide | BinOp::Modulo => Precedence::MULTIPLICATIVE,
        _ => unreachable!("`plain` gives a plain operator"),
    }
}

/// What the parenthesis at `at` in `text` becomes when it's left out: nothing, or a space where
/// a word either side would run into the other (`@fail(why)` is `@fail why`). `None` where
/// what's either side would read as another symbol without it: `0..(.len)` isn't `0...len`.
pub fn paren_replacement(text: &str, at: usize) -> Option<&'static str> {
    let before = text[..at].chars().next_back();
    let after = text[at + 1..].chars().next();
    let (Some(before), Some(after)) = (before, after) else {
        return Some("");
    };
    let word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '"' | '\'');
    let apart =
        |c: char| c.is_whitespace() || matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';');
    match (before, after) {
        (b, a) if apart(b) || apart(a) => Some(""),
        (b, a) if word(b) && word(a) => Some(" "),
        (b, a) if word(b) || word(a) => Some(""),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::paren_replacement;

    /// What each parenthesis of the first group in `text` becomes when it's left out.
    fn left_out(text: &str) -> (Option<&'static str>, Option<&'static str>) {
        (
            paren_replacement(text, text.find('(').unwrap()),
            paren_replacement(text, text.rfind(')').unwrap()),
        )
    }

    #[test]
    fn a_parenthesis_left_out_keeps_what_is_either_side_apart() {
        assert_eq!(left_out("a + (b * c)"), (Some(""), Some("")));
        assert_eq!(left_out("@fail(why)"), (Some(" "), Some("")));
        assert_eq!(left_out("@fail(\"why\")"), (Some(" "), Some("")));
        assert_eq!(left_out("0..(.len - 1)"), (None, Some("")));
        assert_eq!(left_out("0..(n - 1)"), (Some(""), Some("")));
    }
}
