//! `@attribute(Struct | Enum)` above a struct or trait, which makes it an attribute, `@Eq` above
//! what it's for, and `@for T in @Eq { impl Eq for T where T is @fields Eq { … } }`: impls for
//! every struct or enum marked `@Eq`.

use som_base::{advice, label};
use som_ast::{
    Attribute, AttributeTargets, Bound, Expr, Func, Generic, Id, Ident, Item, Param, Path, Struct,
    TypeExpr, Visibility,
};
use som_base::message::code;
use som_base::msg;
use som_lang::{Builtin, IS_KEYWORD, WHERE_KEYWORD};
use som_lexer::TokenKind;

use crate::Parser;
use crate::context::AttributeFor;
use crate::report::RecoveryLevel;

impl Parser<'_> {
    /// At `@attribute(Struct | Enum)`, which declares one. `@attribute(f, Range)` reads one.
    pub(crate) fn at_attribute_declaration(&self) -> bool {
        self.at_builtin(Builtin::Attribute) && self.peek_nth(3) != TokenKind::Comma
    }

    /// `@attribute(Struct | Field)`, at it: what it can be written above.
    pub(super) fn parse_attribute_declaration(&mut self) -> Option<AttributeTargets> {
        self.advance();
        self.expect(TokenKind::OpenParen, "`(` and what the attribute is for, like `(Struct | Enum)`")?;
        let mut targets = AttributeTargets::default();
        loop {
            let on = self.parse_ident("`Struct`, `Enum` or `Field`")?;
            match &*on.name {
                "Struct" => targets.structs = true,
                "Enum" => targets.enums = true,
                "Field" => targets.fields = true,
                _ => self.error_at(
                    on.span.clone(),
                    msg!["an attribute can't be for ", code(on.name.to_string())],
                    msg![
                        "it's for ",
                        code("Struct"),
                        ", ",
                        code("Enum"),
                        " or ",
                        code("Field"),
                        ", or several: ",
                        code("@attribute(Struct | Enum)")
                    ],
                ),
            }
            if !self.eat(TokenKind::Pipe) {
                break;
            }
        }
        self.expect(TokenKind::CloseParen, "`)` after what the attribute is for")?;
        Some(targets)
    }

    /// `@Range(0, 120)` or `@Hidden`, at it. What's in the parentheses becomes a function of its
    /// own, `Range::@new(0, 120)`, so it's checked here, whether anything reads it or not.
    pub(crate) fn parse_attribute(&mut self) -> Option<Attribute> {
        let token = self.peek_token().clone();
        self.advance();
        let name = Ident {
            name: token.text.strip_prefix('@').unwrap_or(&token.text).into(),
            span: token.span.clone(),
        };
        if !self.at(TokenKind::OpenParen) {
            return Some(Attribute { name, value: None });
        }
        let args = self.parse_args()?;
        let span = self.span_from(&token.span);
        // Where the name is, without the `@`.
        let at = &token.span;
        let named = Ident {
            name: name.name.clone(),
            span: som_base::Span::from_range(at.start_offset + 1..at.start_offset + at.length, at.source.clone()),
        };
        let new = Ident {
            name: som_lang::ATTRIBUTE_NEW.into(),
            span: named.span.clone(),
        };
        let call = Expr::Call {
            callee: Path { segments: vec![named.clone(), new], written: None },
            owner_args: Vec::new(),
            type_args: Vec::new(),
            args,
        };
        let body = self.ast.exprs.alloc(call, span.clone());
        let ty = TypeExpr::Named {
            path: Path { segments: vec![named.clone()], written: None },
            args: Vec::new(),
        };
        let returns = self.ast.types.alloc(ty, named.span.clone());
        let func = Func {
            returns: Some(returns),
            body: Some(body),
            when: self.when.conditions.clone(),
            ..super::signature(
                None,
                Visibility::Private,
                Ident { name: som_lang::attribute_value_name(&name.name).into(), span: named.span },
            )
        };
        let value = self.ast.funcs.alloc(func, span);
        self.attribute_values.push(value);
        Some(Attribute { name, value: Some(value) })
    }

    /// What makes attribute struct `id`: a function of its fields, in their order, those with a
    /// default last. As visible as the struct, so what isn't `pub` can still be given.
    pub(super) fn attribute_new(&mut self, id: Id<Struct>) -> Id<Func> {
        let strukt = self.ast.structs[id].clone();
        if let Some(first) = strukt.generics.first() {
            self.error_at(
                first.name.span.clone(),
                "an attribute can't have type parameters",
                "nothing says what they are where it's written above something",
            );
        }
        let mut defaults = false;
        for field in &strukt.fields {
            if defaults && field.default.is_none() {
                self.error_at(
                    field.name.span.clone(),
                    "an attribute's field without a default can't come after one with a default",
                    label("they're given in this order").advice("give it a default, or move it before those that have one"),
                );
            }
            defaults |= field.default.is_some();
        }
        let span = strukt.name.span.clone();
        let path = Path { segments: vec![strukt.name.clone()], written: None };
        let mut params = Vec::new();
        let mut fields = Vec::new();
        for field in &strukt.fields {
            let ty = self.ast.types[field.ty].clone();
            let ty = self.ast.types.alloc(ty, self.ast.types.span(field.ty).clone());
            params.push(Param {
                name: field.name.clone(),
                ty: Some(ty),
                out: false,
                mutable: false,
                default: field.default,
            });
            let value = Expr::Var(Path { segments: vec![field.name.clone()], written: None });
            let value = self.ast.exprs.alloc(value, field.name.span.clone());
            fields.push((field.name.clone(), value));
        }
        let made = Expr::Construct { ty: path.clone(), args: Vec::new(), fields, base: None };
        let body = self.ast.exprs.alloc(made, span.clone());
        let returns = self.ast.types.alloc(TypeExpr::Named { path, args: Vec::new() }, span.clone());
        let name = Ident { name: som_lang::ATTRIBUTE_NEW.into(), span: span.clone() };
        let func = Func {
            params,
            returns: Some(returns),
            body: Some(body),
            ..super::signature(None, strukt.visibility, name)
        };
        self.ast.funcs.alloc(func, span)
    }

    /// At `@for T in @Eq`.
    pub(crate) fn at_attribute_for(&self) -> bool {
        self.at_builtin(Builtin::For)
            && self.peek_nth(1) == TokenKind::Ident
            && self.peek_nth(2) == TokenKind::In
            && self.attribute_ahead(3)
    }

    /// The `@for`, at it: its impls, each for every type marked with the attribute.
    pub(crate) fn parse_attribute_for(&mut self) {
        let read = self.parse_attribute_for_header();
        let Some(header) = read else {
            self.recover(RecoveryLevel::Declaration);
            return;
        };
        let outer = self.ctx.attribute_for.replace(header);
        self.parse_attribute_for_body();
        self.ctx.attribute_for = outer;
    }

    /// `@for T in @Eq {`.
    fn parse_attribute_for_header(&mut self) -> Option<AttributeFor> {
        self.advance();
        let param = self.parse_ident("a name for each marked type")?;
        self.expect(TokenKind::In, "`in`")?;
        let token = self.peek_token().clone();
        self.advance();
        let attribute = Ident {
            name: token.text.strip_prefix('@').unwrap_or(&token.text).into(),
            span: token.span,
        };
        self.expect(TokenKind::OpenBrace, "`{` and the impls")?;
        Some(AttributeFor {
            param,
            attribute,
            optional: None,
        })
    }

    /// Impls, and `@if T is @fields Hash { … }` around some, to the closing `}`.
    fn parse_attribute_for_body(&mut self) {
        while !self.at_eof() && !self.at(TokenKind::CloseBrace) {
            let before = self.pos;
            if self.at_builtin(Builtin::If) {
                self.parse_attribute_if();
                continue;
            }
            if self.at(TokenKind::Impl) {
                match self.parse_impl() {
                    Some(block) => self.add_item(Item::Impl(block)),
                    None => self.recover(RecoveryLevel::Declaration),
                }
                continue;
            }
            self.error_at(
                self.current_span(),
                msg![
                    "only ",
                    code("impl"),
                    " blocks go in an ",
                    code("@for"),
                    " over an attribute's types"
                ],
                msg!["like ", code("impl Eq for T { … }")],
            );
            self.recover(RecoveryLevel::Declaration);
            // Left at an item, which isn't this `@for`'s: a `}` is missing, or was skipped.
            if self.pos == before {
                break;
            }
        }
        self.expect(TokenKind::CloseBrace, "`}` after the impls");
    }

    /// `@if T is @fields Hash { … }`, at `@if`: impls left out for a type whose fields don't
    /// meet the bounds, rather than an error.
    fn parse_attribute_if(&mut self) {
        self.advance();
        let Some(bounds) = self.parse_attribute_if_condition() else {
            self.recover(RecoveryLevel::Declaration);
            return;
        };
        let outer = self.ctx.attribute_for.clone();
        if let Some(header) = &mut self.ctx.attribute_for {
            header.optional.get_or_insert_with(Vec::new).extend(bounds);
        }
        self.parse_attribute_for_body();
        self.ctx.attribute_for = outer;
        // Impls for the types that don't meet it aren't something it can say yet.
        if self.at(TokenKind::Else) {
            let start = self.current_span();
            self.advance();
            if self.at_builtin(Builtin::If) {
                self.advance();
            }
            while !self.at_any(&[TokenKind::OpenBrace, TokenKind::CloseBrace, TokenKind::Eof]) {
                self.advance();
            }
            if self.at(TokenKind::OpenBrace) {
                self.skip_balanced(TokenKind::OpenBrace, TokenKind::CloseBrace);
            }
            let span = self.span_from(&start);
            self.error_at(
                span,
                msg!["an ", code("@if"), " among an attribute's impls can't have an ", code("else")],
                msg![
                    "its impls are left out for a type that doesn't meet it; one for every \
                     other type can't be said yet"
                ],
            );
        }
    }

    /// `T is @fields Hash {`.
    fn parse_attribute_if_condition(&mut self) -> Option<Vec<Bound>> {
        let name = self.parse_ident("the marked type's name")?;
        let param = self.ctx.attribute_for.as_ref().map(|h| h.param.name.clone());
        if param.as_ref().is_some_and(|p| *p != name.name) {
            self.error_at(
                name.span.clone(),
                msg!["an ", code("@if"), " here asks what the marked type has"],
                advice(msg!["write ", code(format!("{} is …", param.unwrap_or_default()))]),
            );
            return None;
        }
        if self.ident_ahead(0) != Some(IS_KEYWORD) {
            self.error_missing("missing `is` and what its fields have to be", "`is`, like `T is @fields Hash`");
            return None;
        }
        self.advance();
        let bounds = self.parse_bound_list()?;
        self.expect(TokenKind::OpenBrace, "`{` and the impls")?;
        Some(bounds)
    }

    /// `Eq + Hash`.
    fn parse_bound_list(&mut self) -> Option<Vec<Bound>> {
        let mut bounds = vec![self.parse_bound()?];
        while self.eat(TokenKind::Plus) {
            bounds.push(self.parse_bound()?);
        }
        Some(bounds)
    }

    /// An impl's generics inside `@for T in @Eq`: `T` first, bounded as the
    /// `@if`s around it say.
    pub(super) fn attribute_for_generics(&self, generics: Vec<Generic>) -> Vec<Generic> {
        let Some(header) = &self.ctx.attribute_for else {
            return generics;
        };
        let param = Generic {
            name: header.param.clone(),
            ty: None,
            bounds: header.optional.clone().unwrap_or_default(),
            signature: None,
            default: None,
            from: None,
        };
        let mut all = vec![param];
        for generic in generics {
            match generic.name.name == all[0].name.name {
                true => all[0].say(generic),
                false => all.push(generic),
            }
        }
        all
    }

    /// `where T is Hash, N: usize`, if it's there: after an impl's target, what its parameters are; after a
    /// function's signature, what those of its impl have to be.
    pub(super) fn parse_where_clause(&mut self) -> Option<Vec<Generic>> {
        self.parse_where_said().map(|said| merged(said.into_iter().map(|(generic, _)| generic)))
    }

    /// Each of what a `where` says, if it's there, and where it's written.
    pub(super) fn parse_where_said(&mut self) -> Option<Vec<(Generic, som_base::Span)>> {
        let mut said = Vec::new();
        if self.ident_ahead(0) != Some(WHERE_KEYWORD) {
            return Some(said);
        }
        self.advance();
        loop {
            let start = self.current_span();
            let generic = self.parse_param_said("a parameter's name")?;
            if self.at(TokenKind::DoubleEquals) {
                self.error_at(
                    self.current_span(),
                    msg!["a ", code(WHERE_KEYWORD), " can't compare a value"],
                    advice(msg![
                        "for one state, write its impl: ",
                        code(format!("impl File<{}> {{ … }}", self.ident_ahead(1).unwrap_or("Open")))
                    ]),
                );
                return None;
            }
            said.push((generic, self.span_from(&start)));
            let more = self.eat(TokenKind::Comma) || self.on_new_line();
            if !more || !self.at(TokenKind::Ident) {
                return Some(said);
            }
        }
    }

    /// Inside `@for T in @Eq`: an impl is of a trait, for `T`.
    pub(super) fn check_attribute_impl(&mut self, has_trait: bool, target: &som_ast::Path) {
        let Some(header) = &self.ctx.attribute_for else {
            return;
        };
        let param = header.param.name.clone();
        let for_param = matches!(&target.segments[..], [only] if only.name == param);
        if has_trait && for_param {
            return;
        }
        self.error_at(
            target.span(),
            msg!["an impl here is of a trait, for each marked type ", code(param.to_string())],
            msg!["like ", code(format!("impl Eq for {param} {{ … }}"))],
        );
    }

    /// The attribute an impl is for, and whether it's left out where its bounds aren't met.
    pub(super) fn attribute_of_impl(&self) -> (Option<Ident>, bool) {
        match &self.ctx.attribute_for {
            Some(header) => (Some(header.attribute.clone()), header.optional.is_some()),
            None => (None, false),
        }
    }
}

/// What's said of the same parameter in more than one place, together.
pub(super) fn merged(said: impl Iterator<Item = Generic>) -> Vec<Generic> {
    let mut all: Vec<Generic> = Vec::new();
    for generic in said {
        match all.iter_mut().find(|g| g.name.name == generic.name.name) {
            Some(before) => before.say(generic),
            None => all.push(generic),
        }
    }
    all
}
