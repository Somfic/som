//! `@variant if u.shadows { … }` and `@variant match u.kind { … }`: a version of a shader for each
//! way it goes. Read as the `if` or `match` it is, with each uniform it goes by given to
//! `som::shader::variant`, which gives it back: the shader compiler knows it by that.

use som_ast::{BinOp, Expr, Id};
use som_base::message::code;
use som_base::msg;
use som_lang::Builtin;
use som_lexer::TokenKind;

use crate::Parser;

impl Parser<'_> {
    /// Past the `@variant`: the `if` or `match` after it is one.
    pub(crate) fn eat_variant(&mut self) {
        let at = self.current_span();
        self.advance();
        self.variant = matches!(self.peek(), TokenKind::If | TokenKind::Match);
        if !self.variant {
            let name = Builtin::Variant.name();
            self.error_at(
                at,
                msg![code(name), " goes before an ", code("if"), " or a ", code("match")],
                msg![
                    "a version of the shader for each way it goes: ",
                    code(format!("{name} if u.shadows {{ … }}"))
                ],
            );
        }
    }

    /// `condition` with each part of it that `!`, `&&` and `||` join given to `shader::variant`.
    pub(crate) fn picks_variant(&mut self, condition: Id<Expr>) -> Id<Expr> {
        let span = self.ast.exprs.span(condition).clone();
        let picked = match self.ast.exprs[condition].clone() {
            Expr::Hole => return condition,
            Expr::Binary { op: op @ (BinOp::And | BinOp::Or), lhs, rhs } => {
                let (lhs, rhs) = (self.picks_variant(lhs), self.picks_variant(rhs));
                Expr::Binary { op, lhs, rhs }
            }
            Expr::Not(of) => Expr::Not(self.picks_variant(of)),
            _ => self.std_call("shader", "variant", vec![condition], &span),
        };
        self.ast.exprs.alloc(picked, span)
    }
}
