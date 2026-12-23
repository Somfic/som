//! What a `@draft` in the program leaves to be checked as it runs, said where each check is: a
//! hint, which an editor shows as faint dots.

use som_ast::{Ast, Expr, Id, Span};
use som_base::message::code;
use som_base::{Diagnostic, Label, Message, msg};
use som_resolve::Names;
use som_typeck::{Typed, Unproven};

#[derive(Clone, Debug)]
pub struct Drafted {
    /// What's checked: an index, a divisor, a number, or the name of what's called.
    pub at: Span,
    /// Why it is.
    pub why: Message,
}

impl Drafted {
    pub fn to_diagnostic(&self) -> Diagnostic {
        // All of it in the message, which is what an editor shows.
        let mut message = msg!["checked as the program runs: "];
        message.push(self.why.clone());
        Diagnostic::hint(message).with_label(Label::primary(self.at.clone(), ""))
    }
}

/// Each check `unproven` takes, in the order they're written.
pub(crate) fn find(ast: &Ast, names: &Names, typed: &Typed, unproven: &Unproven) -> Vec<Drafted> {
    let span = |e: Id<Expr>| ast.exprs.span(e).clone();
    let outside = || msg!["it isn't known to be inside"];
    let mut found = Vec::new();
    let mut add = |at, why| found.push(Drafted { at, why });
    for &index in &unproven.indexes {
        add(span(index), outside());
    }
    for &divisor in &unproven.divisors {
        add(span(divisor), msg!["it isn't known not to be 0"]);
    }
    for &expr in &unproven.conversions {
        let ty = typed.int_conversion(expr).map(|ty| typed.display(ty, names)).unwrap_or_default();
        add(span(expr), msg!["it isn't known to fit in ", code(ty)]);
    }
    for (&call, conditions) in &unproven.requires {
        let at = match &ast.exprs[call] {
            Expr::Index { index, .. } => {
                add(span(*index), outside());
                continue;
            }
            Expr::MethodCall { method, .. } => method.span.clone(),
            Expr::Field { field, .. } => field.span.clone(),
            Expr::Call { callee, .. } => match callee.segments.last() {
                Some(name) => name.span.clone(),
                None => span(call),
            },
            _ => span(call),
        };
        for &condition in conditions {
            let text = ast.exprs.span(condition).get_text().to_string();
            add(at.clone(), msg!["it requires ", code(text), ", which isn't known to hold"]);
        }
    }
    found.sort_by_key(|d| (d.at.source.identifier().to_string(), d.at.start_offset, d.why.plain()));
    // Copies an `@for` wrote out are of the same code.
    found.dedup_by_key(|d| (d.at.source.identifier().to_string(), d.at.start_offset, d.why.plain()));
    found
}
