//! `(a, b)`: values side by side, each of its own type. A tuple is the standard library's
//! `Tuple2<A, B>` (to `Tuple8`), whose fields are numbered: `(a, b)` is made as
//! `som::Tuple2 { 0: a, 1: b }`, and `(x, 0)` matches as `som::Tuple2 { 0: x, 1: 0 }`.

use som_ast::{Expr, Id, Ident, Path, Pattern, PatternFields, Span, Stmt, TypeExpr};
use som_lexer::TokenKind;
use som_lang::{LangStruct, PRELUDE_MODULE};

use crate::Parser;
use crate::expr::pattern::WILDCARD;

/// The most values a tuple holds.
pub(crate) const MAX_TUPLE: usize = LangStruct::TUPLES.len() + 1;

impl Parser<'_> {
    /// Reports a tuple of `len` values, from `start` to here, that's too short or too long to
    /// be one.
    pub(crate) fn check_tuple_len(&mut self, len: usize, start: &Span) -> Option<()> {
        let (message, hint) = match len {
            2..=MAX_TUPLE => return Some(()),
            ..2 => (
                format!("a tuple holds at least 2 values, not {len}"),
                "for one value, leave out the parentheses",
            ),
            _ => (
                format!("a tuple holds at most {MAX_TUPLE} values, not {len}"),
                "for more, declare a struct with a name for each",
            ),
        };
        self.error_at(self.span_from(start), message, hint);
        None
    }

    /// `(a, b)`, its values parsed.
    pub(crate) fn tuple_expr(&self, values: Vec<Id<Expr>>, span: &Span) -> Expr {
        Expr::Construct {
            ty: tuple_path(values.len(), span),
            args: Vec::new(),
            fields: numbered(values, |&v| self.ast.exprs.span(v).clone()),
            base: None,
        }
    }

    /// `(a, 0)`, its patterns parsed.
    pub(crate) fn tuple_pattern(&self, pats: Vec<Id<Pattern>>, span: &Span) -> Pattern {
        Pattern::Variant {
            path: tuple_path(pats.len(), span),
            fields: PatternFields::Named {
                fields: numbered(pats, |&p| self.ast.patterns.span(p).clone()),
                rest: false,
            },
        }
    }
}

/// `som::Tuple2`: by its full name, which a program's own names don't hide.
fn tuple_path(len: usize, span: &Span) -> Path {
    let tuple = LangStruct::tuple(len).expect("checked: as long as a tuple can be");
    let segment = |name: &str| Ident {
        name: name.into(),
        span: span.clone(),
    };
    Path {
        segments: vec![segment(PRELUDE_MODULE), segment(tuple.name())],
    }
}

/// Each of `items` with the field it's in: `0`, `1`, ….
fn numbered<T>(items: Vec<T>, span: impl Fn(&T) -> Span) -> Vec<(Ident, T)> {
    (items.into_iter().enumerate())
        .map(|(i, item)| {
            let name = Ident {
                name: i.to_string().into(),
                span: span(&item),
            };
            (name, item)
        })
        .collect()
}

/// What `let (a, mut b, _, (c, d)) = …` names: a variable, nothing, or the values of a tuple
/// in turn.
pub(crate) enum LetNames {
    Name { name: Ident, mutable: bool },
    Skip,
    Tuple { names: Vec<LetNames>, span: Span },
}

impl Parser<'_> {
    /// `(a, mut b, _, (c, d))`, at its `(`. With `all_mutable`, `let mut (…)`, every name is.
    pub(crate) fn parse_let_names(&mut self, all_mutable: bool) -> Option<LetNames> {
        let start = self.current_span();
        self.expect(TokenKind::OpenParen, "the names")?;
        let names = self.parse_comma_list(TokenKind::CloseParen, |p| {
            if p.at(TokenKind::OpenParen) {
                return p.parse_let_names(all_mutable);
            }
            let mutable = p.eat(TokenKind::Mut) || all_mutable;
            let name = p.parse_ident("a variable name")?;
            Some(match &*name.name {
                WILDCARD => LetNames::Skip,
                _ => LetNames::Name { name, mutable },
            })
        })?;
        self.expect(TokenKind::CloseParen, "`)` after the names")?;
        self.check_tuple_len(names.len(), &start)?;
        Some(LetNames::Tuple {
            names,
            span: self.span_from(&start),
        })
    }

    /// The `let`s taking `value` apart as `names` says, after `stmts`: the tuple first, in a
    /// variable no code can name, typed as a tuple of as many values as there are names; then
    /// each name, from its value.
    pub(crate) fn destructure(
        &mut self,
        names: LetNames,
        value: Id<Expr>,
        span: &Span,
        stmts: &mut Vec<Id<Stmt>>,
    ) {
        match names {
            LetNames::Skip => {}
            LetNames::Name { name, mutable } => {
                let stmt = Stmt::Let {
                    name,
                    mutable,
                    ty: None,
                    value,
                };
                stmts.push(self.ast.stmts.alloc(stmt, span.clone()));
            }
            LetNames::Tuple { names, span: at } => {
                let hidden = Ident {
                    name: format!(" let{}", stmts.len()).into(),
                    span: at.clone(),
                };
                let values = (names.iter())
                    .map(|_| self.ast.types.alloc(TypeExpr::Infer, at.clone()))
                    .collect();
                let ty = self.ast.types.alloc(TypeExpr::Tuple(values), at.clone());
                let stmt = Stmt::Let {
                    name: hidden.clone(),
                    mutable: false,
                    ty: Some(ty),
                    value,
                };
                stmts.push(self.ast.stmts.alloc(stmt, span.clone()));
                for (i, names) in names.into_iter().enumerate() {
                    let object = Expr::Var(Path {
                        segments: vec![hidden.clone()],
                    });
                    let object = self.ast.exprs.alloc(object, at.clone());
                    let index = self.ast.exprs.alloc(Expr::Int(i as i128), at.clone());
                    let value = Expr::Index { object, index };
                    let value = self.ast.exprs.alloc(value, at.clone());
                    self.destructure(names, value, span, stmts);
                }
            }
        }
    }
}
