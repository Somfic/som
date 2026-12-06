//! `attribute Eq`, and `@for T in @attribute(Eq) { impl Eq for T where T: @fields Eq { … } }`:
//! impls for every struct or enum marked `@Eq`.

use som_ast::{Attribute, Bound, Generic, Ident, Item};
use som_base::message::code;
use som_base::msg;
use som_lang::{ATTRIBUTE_KEYWORD, Builtin, WHERE_KEYWORD};
use som_lexer::TokenKind;

use crate::Parser;
use crate::context::AttributeFor;
use crate::report::RecoveryLevel;

impl Parser<'_> {
    /// At `attribute Eq`, `at` tokens ahead.
    pub(crate) fn at_attribute(&self, at: usize) -> bool {
        self.ident_ahead(at) == Some(ATTRIBUTE_KEYWORD) && self.peek_nth(at + 1) == TokenKind::Ident
    }

    /// `attribute Eq`, at `attribute`.
    pub(super) fn parse_attribute(&mut self) -> Option<Attribute> {
        let doc = self.doc_comment();
        self.advance();
        let name = self.parse_ident("an attribute's name")?;
        self.expect_terminator("a semicolon after the attribute")?;
        Some(Attribute {
            doc,
            visibility: std::mem::take(&mut self.visibility),
            name,
        })
    }

    /// At `@for T in @attribute(`.
    pub(crate) fn at_attribute_for(&self) -> bool {
        self.at_builtin(Builtin::For)
            && self.peek_nth(1) == TokenKind::Ident
            && self.peek_nth(2) == TokenKind::In
            && self.builtin_ahead(3) == Some(Builtin::Attribute)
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

    /// `@for T in @attribute(Eq) {`.
    fn parse_attribute_for_header(&mut self) -> Option<AttributeFor> {
        self.advance();
        let param = self.parse_ident("a name for each marked type")?;
        self.expect(TokenKind::In, "`in`")?;
        self.advance();
        self.expect(TokenKind::OpenParen, "`(` and the attribute")?;
        let attribute = self.parse_ident("an attribute's name")?;
        self.expect(TokenKind::CloseParen, "`)` after the attribute")?;
        self.expect(TokenKind::OpenBrace, "`{` and the impls")?;
        Some(AttributeFor {
            param,
            attribute,
            optional: None,
        })
    }

    /// Impls, and `@if T: @fields Hash { … }` around some, to the closing `}`.
    fn parse_attribute_for_body(&mut self) {
        while !self.at_eof() && !self.at(TokenKind::CloseBrace) {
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
        }
        self.expect(TokenKind::CloseBrace, "`}` after the impls");
    }

    /// `@if T: @fields Hash { … }`, at `@if`: impls left out for a type whose fields don't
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

    /// `T: @fields Hash {`.
    fn parse_attribute_if_condition(&mut self) -> Option<Vec<Bound>> {
        let name = self.parse_ident("the marked type's name")?;
        let param = self.ctx.attribute_for.as_ref().map(|h| h.param.name.clone());
        if param.as_ref().is_some_and(|p| *p != name.name) {
            self.error_at(
                name.span.clone(),
                msg!["an ", code("@if"), " here asks what the marked type has"],
                msg!["write ", code(format!("{}: …", param.unwrap_or_default()))],
            );
            return None;
        }
        self.expect(TokenKind::Colon, "`:` and what its fields have to have")?;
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

    /// An impl's generics inside `@for T in @attribute(Eq)`: `T` first, bounded as the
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
        };
        std::iter::once(param).chain(generics).collect()
    }

    /// `where T: @fields Eq, U: Hash` after an impl's target: bounds on its parameters.
    pub(super) fn parse_where_clause(&mut self, generics: &mut [Generic]) -> Option<()> {
        if self.ident_ahead(0) != Some(WHERE_KEYWORD) {
            return Some(());
        }
        self.advance();
        loop {
            let name = self.parse_ident("a parameter of the impl")?;
            self.expect(TokenKind::Colon, "`:` and what it has to have")?;
            let bounds = self.parse_bound_list()?;
            match generics.iter_mut().find(|g| g.name.name == name.name) {
                Some(generic) => generic.bounds.extend(bounds),
                None => self.error_at(
                    name.span.clone(),
                    msg![code(name.name.to_string()), " isn't a parameter of this impl"],
                    "a `where` bounds the impl's own parameters",
                ),
            }
            if !self.eat(TokenKind::Comma) || self.at(TokenKind::OpenBrace) {
                return Some(());
            }
        }
    }

    /// Inside `@for T in @attribute(Eq)`: an impl is of a trait, for `T`.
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
