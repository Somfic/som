//! `(a, b)`: values side by side, each of its own type, maybe with names, `(w: 640, h: 480)`.
//! A tuple is the standard library's `Tuple2` (to `Tuple8`), whose fields are numbered:
//! `(a, b)` is made as `som::Tuple2 { 0: a, 1: b }`, its names kept beside it, and `(x, 0)`
//! matches as `som::Tuple2 { 0: x, 1: 0 }`. What the names are, the type checker works out.

use som_base::advice;
use som_ast::{
    Expr, Id, Ident, Path, Pattern, PatternFields, Span, Stmt, TupleNames, TypeExpr,
};
use som_lang::{LangStruct, PRELUDE_MODULE};
use som_lexer::TokenKind;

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

    /// Reports each name another of a tuple's values has too. What's after it is still read.
    pub(crate) fn check_tuple_names(&mut self, names: &[Ident]) {
        for (i, name) in names.iter().enumerate() {
            if names[..i].iter().any(|n| n.name == name.name) {
                self.error_at(
                    name.span.clone(),
                    format!("two of the tuple's values are named `{}`", name.name),
                    advice("give each value a name of its own"),
                );
            }
        }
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

    /// `(0, b)`, `(w: 0, ..)`, at its `(`: by position or by name, the rest left out with
    /// `..`. Each field of the pattern is named as the value it matches, by its position or
    /// its name. `(p)` is `p`.
    pub(crate) fn parse_tuple_pattern(&mut self, start: &Span) -> Option<Id<Pattern>> {
        self.expect(TokenKind::OpenParen, "a tuple pattern")?;
        let named = self.at(TokenKind::Ident) && self.peek_nth(1) == TokenKind::Colon;
        let mut fields = Vec::new();
        let mut rest = false;
        while !self.at(TokenKind::CloseParen) && !self.at_eof() {
            if self.eat(TokenKind::DotDot) {
                rest = true;
                break;
            }
            // By name, `h` is short for `h: h`.
            if named && self.at(TokenKind::Ident) && self.peek_nth(1) != TokenKind::Colon {
                let name = self.parse_ident("a value's name")?;
                let binding = Pattern::Binding {
                    name: name.clone(),
                    mutable: false,
                };
                let pattern = self.ast.patterns.alloc(binding, name.span.clone());
                fields.push((name, pattern));
            } else {
                let field = match named {
                    true => {
                        let name = self.parse_ident("a value's name")?;
                        self.expect(TokenKind::Colon, "`:` and the value's pattern")?;
                        name
                    }
                    false => Ident {
                        name: fields.len().to_string().into(),
                        span: self.current_span(),
                    },
                };
                fields.push((field, self.parse_pattern()?));
            }
            if !self.list_continues(TokenKind::CloseParen) {
                break;
            }
        }
        self.expect(TokenKind::CloseParen, "a closing parenthesis")?;
        if let [(_, only)] = fields[..]
            && !named
            && !rest
        {
            return Some(only);
        }
        if !rest {
            self.check_tuple_len(fields.len(), start)?;
        }
        let names: Vec<Ident> = fields.iter().map(|(name, _)| name.clone()).collect();
        self.check_tuple_names(&names);
        let span = self.span_from(start);
        // With `..`, as long as the tuple matched: a `Tuple2` until that's known.
        let path = tuple_path(fields.len().clamp(2, MAX_TUPLE), &span);
        let pattern = Pattern::Variant {
            path,
            fields: PatternFields::Named { fields, rest },
        };
        Some(self.ast.patterns.alloc(pattern, span))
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
        written: None,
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
/// in turn, by position or, `(w: width, ..)`, by name.
pub(crate) enum LetNames {
    Name { name: Ident, mutable: bool },
    Skip,
    Tuple {
        names: Vec<(Option<Ident>, LetNames)>,
        span: Span,
    },
    /// `[x, y, _]`: an array's.
    Array { names: Vec<LetNames>, span: Span },
}

impl Parser<'_> {
    /// `(a, mut b, _, (c, d))` or `(w: width, h: _)`, at its `(`. With `all_mutable`,
    /// `let mut (…)`, every name is.
    pub(crate) fn parse_let_names(&mut self, all_mutable: bool) -> Option<LetNames> {
        let start = self.current_span();
        if self.eat(TokenKind::OpenBracket) {
            let mut names = Vec::new();
            while !self.at(TokenKind::CloseBracket) && !self.at_eof() {
                names.push(self.parse_let_name(all_mutable)?);
                if !self.list_continues(TokenKind::CloseBracket) {
                    break;
                }
            }
            self.expect(TokenKind::CloseBracket, "`]` after the names")?;
            return Some(LetNames::Array {
                names,
                span: self.span_from(&start),
            });
        }
        self.expect(TokenKind::OpenParen, "the names")?;
        let named = self.at(TokenKind::Ident) && self.peek_nth(1) == TokenKind::Colon;
        let mut names = Vec::new();
        while !self.at(TokenKind::CloseParen) && !self.at_eof() {
            // `(w: width, ..)`: the values not named are left as they are.
            if named && self.eat(TokenKind::DotDot) {
                break;
            }
            let field = match named {
                true => {
                    let field = self.parse_ident("a value's name")?;
                    self.expect(TokenKind::Colon, "`:` and the variable's name")?;
                    Some(field)
                }
                false => None,
            };
            let name = self.parse_let_name(all_mutable)?;
            names.push((field, name));
            if !self.list_continues(TokenKind::CloseParen) {
                break;
            }
        }
        self.expect(TokenKind::CloseParen, "`)` after the names")?;
        if !named {
            self.check_tuple_len(names.len(), &start)?;
        }
        Some(LetNames::Tuple {
            names,
            span: self.span_from(&start),
        })
    }

    /// One of the names: `a`, `mut b`, `_`, or what takes a value apart in turn.
    fn parse_let_name(&mut self, all_mutable: bool) -> Option<LetNames> {
        if self.at(TokenKind::OpenParen) || self.at(TokenKind::OpenBracket) {
            return self.parse_let_names(all_mutable);
        }
        let mutable = self.eat(TokenKind::Mut) || all_mutable;
        let name = self.parse_ident("a variable name")?;
        Some(match &*name.name {
            WILDCARD => LetNames::Skip,
            _ => LetNames::Name { name, mutable },
        })
    }

    /// The `let`s taking `value` apart as `names` says, after `stmts`: the tuple first, in a
    /// variable no code can name; then each name, from its value. By position, the tuple is
    /// typed as one of as many values as there are names, whatever their names.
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
            // `let hidden: [_; 3] = value`, and each name from its place in it.
            LetNames::Array { names, span: at } => {
                let hidden = Ident {
                    name: format!(" let{}", stmts.len()).into(),
                    span: at.clone(),
                };
                let element = self.ast.types.alloc(TypeExpr::Infer, at.clone());
                let len = self.ast.types.alloc(TypeExpr::Int(names.len() as u128), at.clone());
                let ty = self.ast.types.alloc(TypeExpr::Array { element, len }, at.clone());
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
                        written: None,
                    });
                    let object = self.ast.exprs.alloc(object, at.clone());
                    let index = self.ast.exprs.alloc(Expr::Int(i as i128), at.clone());
                    let value = self.ast.exprs.alloc(Expr::Index { object, index }, at.clone());
                    self.destructure(names, value, span, stmts);
                }
            }
            LetNames::Tuple { names, span: at } => {
                let hidden = Ident {
                    name: format!(" let{}", stmts.len()).into(),
                    span: at.clone(),
                };
                let by_position = names.iter().all(|(field, _)| field.is_none());
                let ty = by_position.then(|| {
                    let elements = (names.iter())
                        .map(|_| self.ast.types.alloc(TypeExpr::Infer, at.clone()))
                        .collect();
                    let tuple = TypeExpr::Tuple {
                        elements,
                        names: TupleNames::Any,
                    };
                    self.ast.types.alloc(tuple, at.clone())
                });
                let stmt = Stmt::Let {
                    name: hidden.clone(),
                    mutable: false,
                    ty,
                    value,
                };
                stmts.push(self.ast.stmts.alloc(stmt, span.clone()));
                for (i, (field, names)) in names.into_iter().enumerate() {
                    let object = Expr::Var(Path {
                        segments: vec![hidden.clone()],
                        written: None,
                    });
                    let object = self.ast.exprs.alloc(object, at.clone());
                    let value = match field {
                        // `size.w`.
                        Some(field) => Expr::Field { object, field },
                        // `pair[0]`.
                        None => {
                            let index = self.ast.exprs.alloc(Expr::Int(i as i128), at.clone());
                            Expr::Index { object, index }
                        }
                    };
                    let value = self.ast.exprs.alloc(value, at.clone());
                    self.destructure(names, value, span, stmts);
                }
            }
        }
    }
}
