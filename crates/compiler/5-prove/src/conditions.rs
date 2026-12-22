//! Conditions that are always true, or never: `if i < xs.len` where that's known already, a
//! `u8` that's `>= 0`, the `else if` that's all that's left, `i < n && i < n + 1`'s right
//! side. Each is judged with what's known where it's worked out, every time it's gone
//! through (once for each time round a loop gone round a few times, say), and is only
//! settled if it was the same every time. Where what's known contradicts itself, code that
//! never runs, it says nothing.

use som_ast::{BinOp, Expr, Id, Stmt};
use som_base::message::code;
use som_base::{Fix, Span, msg};

use crate::{Prover, as_is};

/// A condition that's always the same, wherever it's worked out.
#[derive(Debug, Clone)]
pub struct Settled {
    pub span: Span,
    /// Always true, or always false.
    pub truth: bool,
    pub kind: Kind,
    pub fix: Option<Fix>,
}

/// What a settled condition is of, which it's said in terms of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// An `if`'s, or an `if` giving a value's.
    If,
    ElseIf,
    While,
    /// One side of an `&&` or `||`.
    Side,
    /// A comparison, `&&` or `||` given as a value: `fn byte(b: u8) -> bool = b >= 0`.
    Value,
}

/// Where a condition is worked out: what a fix changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Part {
    /// An `if` statement's, without an `else` and with one.
    If(Id<Stmt>),
    IfElse(Id<Stmt>),
    /// An `if` giving a value: it, and its two sides.
    Conditional {
        whole: Id<Expr>,
        then: Id<Expr>,
        otherwise: Id<Expr>,
    },
    While,
    /// One side of an `&&` or `||`: the operator and both sides.
    Side(BinOp, Id<Expr>, Id<Expr>),
    Value,
}

/// What a condition, or a side of one, was each time it was gone through.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Seen {
    Always(bool),
    /// Not known, or different times.
    Either,
}

/// Where a condition is, as said by the most telling place it was judged at: an `if`'s
/// condition is first judged as the comparison it is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct At(Part);

impl Prover<'_> {
    /// Judges `condition`, worked out as `part`, with what's known now: it, and each side of
    /// an `&&` or `||` in it with what the sides before it say.
    pub(crate) fn judge(&mut self, condition: Id<Expr>, part: Part) {
        if self.quiet {
            return;
        }
        let seen = self.seen_now(condition);
        let entry = self.conditions.entry(condition).or_insert((seen, At(part)));
        entry.0 = match (entry.0, seen) {
            (now, None) => now,
            (Some(a), Some(b)) if a == b => Some(a),
            (Some(_), Some(_)) => Some(Seen::Either),
            (None, now) => now,
        };
        if part != Part::Value {
            entry.1 = At(part);
        }
        if let Expr::Binary {
            op: op @ (BinOp::And | BinOp::Or),
            lhs,
            rhs,
        } = self.ast.exprs[condition]
        {
            self.judge(lhs, Part::Side(op, lhs, rhs));
            let mark = self.facts.mark();
            let cond = self.cond(lhs, op == BinOp::And, &as_is);
            self.facts.assume(&cond);
            self.judge(rhs, Part::Side(op, lhs, rhs));
            self.facts.forget_since(mark);
        }
    }

    /// What `expr` is with what's known now: `None` where what's known contradicts itself, as
    /// in code that never runs, which says nothing of it.
    fn seen_now(&mut self, expr: Id<Expr>) -> Option<Seen> {
        if !self.reads_variable(expr) || self.is_bare_flag(expr) {
            return Some(Seen::Either);
        }
        let cond = self.cond(expr, true, &as_is);
        match (self.facts.holds(&cond), self.facts.refuted(&cond)) {
            (true, true) => None,
            (true, false) => Some(Seen::Always(true)),
            (false, true) => Some(Seen::Always(false)),
            (false, false) => Some(Seen::Either),
        }
    }

    /// Whether `expr` reads a variable, a parameter or a field of one: `while true` and
    /// `if DEBUG` are as they're meant to be.
    pub(crate) fn reads_variable(&self, expr: Id<Expr>) -> bool {
        match &self.ast.exprs[expr] {
            Expr::Var(_) => (self.names.expr(expr))
                .is_some_and(|def| self.names.def(def).kind.is_variable()),
            Expr::Binary { lhs, rhs, .. } => self.reads_variable(*lhs) || self.reads_variable(*rhs),
            Expr::Not(inner) | Expr::Neg(inner) | Expr::Deref(inner) => self.reads_variable(*inner),
            Expr::Field { object, .. } => self.reads_variable(*object),
            Expr::Cast { value, .. } => self.reads_variable(*value),
            _ => false,
        }
    }

    /// Whether `expr` is a `bool` variable or field as it is, `if debug`: one set once to turn
    /// something on or off is as it's meant to be, whatever it's set to.
    fn is_bare_flag(&self, expr: Id<Expr>) -> bool {
        let mut expr = expr;
        while let Expr::Not(inner) = self.ast.exprs[expr] {
            expr = inner;
        }
        matches!(self.ast.exprs[expr], Expr::Var(_) | Expr::Field { .. })
    }

    /// The conditions that were always the same, the outermost of each: not a side of an
    /// `&&` or `||` that was itself.
    pub(crate) fn settled(&self) -> Vec<Settled> {
        let always = |expr: Id<Expr>| match self.conditions.get(&expr) {
            Some((Some(Seen::Always(truth)), _)) => Some(*truth),
            _ => None,
        };
        let mut settled = Vec::new();
        for (&expr, &(_, At(part))) in &self.conditions {
            let Some(truth) = always(expr) else {
                continue;
            };
            if let Part::Side(_, lhs, rhs) = part
                && self.whole_of(lhs, rhs).is_some_and(|whole| always(whole).is_some())
            {
                continue;
            }
            let span = self.ast.exprs.span(expr).clone();
            // `@contract .len <= .mem.capacity`, `@require i < n`: saying what holds is their point.
            if self.in_attribute(&span) {
                continue;
            }
            let kind = match part {
                Part::If(_) | Part::IfElse(_) | Part::Conditional { .. } if self.after_else(&span) => Kind::ElseIf,
                Part::If(_) | Part::IfElse(_) | Part::Conditional { .. } => Kind::If,
                Part::While => Kind::While,
                Part::Side(..) => Kind::Side,
                Part::Value => Kind::Value,
            };
            let fix = self.settled_fix(expr, &span, truth, part, kind);
            settled.push(Settled {
                span,
                truth,
                kind,
                fix,
            });
        }
        settled.sort_by_key(|s| (s.span.source.identifier().to_string(), s.span.start_offset));
        settled
    }

    /// Whether `span` is in a line that's an attribute's, `@contract …` or `@require …`.
    fn in_attribute(&self, span: &Span) -> bool {
        let text = span.source.content();
        let line = text[..span.start_offset].rfind('\n').map_or(0, |n| n + 1);
        text[line..].trim_start().starts_with('@')
    }

    /// The `&&` or `||` whose sides are `lhs` and `rhs`.
    fn whole_of(&self, lhs: Id<Expr>, rhs: Id<Expr>) -> Option<Id<Expr>> {
        (self.conditions.keys().copied()).find(|&e| {
            matches!(self.ast.exprs[e], Expr::Binary { lhs: l, rhs: r, .. } if l == lhs && r == rhs)
        })
    }

    /// Whether the condition at `span` is an `else if`'s.
    fn after_else(&self, span: &Span) -> bool {
        let before = &span.source.content()[..span.start_offset];
        (before.trim_end().strip_suffix("if")).is_some_and(|b| b.trim_end().ends_with("else"))
    }

    /// The `if` statement `stmt`, `condition` always true, as what it guards alone: the
    /// body where it is, or, where it declares something that the rest could then see, as a
    /// block of its own.
    fn without_condition(&self, stmt: Id<Stmt>, condition: &Span) -> Option<Fix> {
        let Stmt::If { then, otherwise, .. } = &self.ast.stmts[stmt] else {
            return None;
        };
        let last = then.last()?;
        let whole = self.ast.stmts.span(stmt).clone();
        let text = whole.source.content();
        let source = whole.source.clone();
        if whole.source.identifier() != condition.source.identifier() {
            return None;
        }
        let whole_end = whole.start_offset + whole.length;
        // The block's braces: after the condition, and after its last statement.
        let after = condition.start_offset + condition.length;
        let open = after + text.get(after..)?.find('{')?;
        let between = &text[after..open];
        if !between.trim_matches(|c: char| c.is_whitespace() || c == ')').is_empty() {
            return None;
        }
        let last_end = {
            let span = self.ast.stmts.span(*last);
            span.start_offset + span.length
        };
        let close = match otherwise {
            None => whole_end.checked_sub(1)?,
            Some(_) => last_end + text.get(last_end..)?.find('}')?,
        };
        if text.get(close..close + 1)? != "}"
            || close < open
            || !text[last_end.min(close)..close].trim().is_empty()
        {
            return None;
        }
        let title = msg!["remove the condition ", code(condition.get_text().to_string())];
        let declares = then.iter().any(|&s| {
            matches!(
                self.ast.stmts[s],
                Stmt::Let { .. } | Stmt::Const(_) | Stmt::Use(_)
            )
        });
        let multiline = (self.ast.exprs.iter()).any(|(id, e)| {
            let at = self.ast.exprs.span(id);
            matches!(e, Expr::Str(_) | Expr::Interpolated(_))
                && at.source.identifier() == source.identifier()
                && at.start_offset < close
                && at.start_offset + at.length > open
                && at.get_text().contains('\n')
        });
        let line_start = text[..whole.start_offset].rfind('\n').map_or(0, |n| n + 1);
        let outer = &text[line_start..whole.start_offset];
        if declares || multiline || !outer.trim().is_empty() {
            // `{ … }` stays: what it declares is seen only inside it, as before.
            let mut edits = vec![(Span::from_range(whole.start_offset..open, source.clone()), String::new())];
            if otherwise.is_some() {
                edits.push((Span::from_range(close + 1..whole_end, source), String::new()));
            }
            return Some(Fix { title, edits });
        }
        // The body, a line at a time, as far in as the `if` is.
        let body = &text[open + 1..close];
        let mut lines: Vec<&str> = body.split('\n').collect();
        if lines.first().is_some_and(|l| l.trim().is_empty()) && lines.len() > 1 {
            lines.remove(0);
        }
        if lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.pop();
        }
        let least = (lines.iter())
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.len() - l.trim_start().len())
            .min()
            .unwrap_or(0);
        let mut out = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let line = match line.trim().is_empty() {
                true => String::new(),
                false => line[least..].trim_end().to_string(),
            };
            out.push(match i {
                0 => line.trim_start().to_string(),
                _ if line.is_empty() => line,
                _ => format!("{outer}{line}"),
            });
        }
        // Where the body was written on one line, `if c { x }`: just it.
        let written = out.join("\n");
        Some(Fix {
            title,
            edits: vec![(whole, written)],
        })
    }

    /// What to write instead: an `&&` without its side that's always true, an `||` without
    /// its side that's never; the side of an `if` giving a value that's always given; `else`
    /// for an `else if` without an `else` of its own that's always true.
    fn settled_fix(&self, expr: Id<Expr>, span: &Span, truth: bool, part: Part, kind: Kind) -> Option<Fix> {
        let text = span.source.content();
        let source = span.source.clone();
        match part {
            Part::Side(op, lhs, rhs) if truth == (op == BinOp::And) => {
                let (l, r) = (self.ast.exprs.span(lhs), self.ast.exprs.span(rhs));
                let range = match expr == lhs {
                    true => l.start_offset..r.start_offset,
                    false => l.start_offset + l.length..r.start_offset + r.length,
                };
                let removed = Span::from_range(range, source);
                Some(Fix::replace(msg!["remove ", code(removed.get_text().trim())], removed, ""))
            }
            Part::Conditional { whole, then, otherwise } => {
                let mut given = if truth { then } else { otherwise };
                // `{ x }` is `x`, but after an `else`.
                if let Expr::Block { stmts, value: Some(value) } = &self.ast.exprs[given]
                    && stmts.is_empty()
                    && kind != Kind::ElseIf
                {
                    given = *value;
                }
                let given = self.ast.exprs.span(given).get_text().to_string();
                let whole = self.ast.exprs.span(whole).clone();
                Some(Fix::replace(msg!["write ", code(&given), " alone"], whole, given))
            }
            Part::If(stmt) | Part::IfElse(stmt) if truth && kind == Kind::If => {
                self.without_condition(stmt, span)
            }
            Part::If(_) if truth && kind == Kind::ElseIf => {
                let start = text[..span.start_offset].trim_end().len() - "if".len();
                let after = span.start_offset + span.length;
                let end = after + (text[after..].len() - text[after..].trim_start().len());
                let condition = Span::from_range(start..end, source);
                Some(Fix::replace(msg!["write ", code("else")], condition, ""))
            }
            _ => None,
        }
    }
}
