use som_ast::{
    AssocType, Bound, Const, Expr, Func, Generic, Id, Ident, Impl, ImplHeader, Path, Said, Trait, TraitAlias,
    TypeExpr,
};
use som_base::message::code;
use som_base::{Span, label, msg};
use som_lang::Builtin;
use som_lexer::TokenKind;

use super::attribute::merged;
use super::signature;
use crate::Parser;
use crate::report::RecoveryLevel;

pub(super) type TraitRef = (Path, Vec<Id<TypeExpr>>);

/// What `impl<…>` says: none of it, mostly.
struct Params {
    /// The `impl`.
    after: Span,
    span: Option<Span>,
    said: Vec<(Generic, Span)>,
}

/// What an `impl` block holds.
#[derive(Default)]
struct Members {
    methods: Vec<Id<Func>>,
    types: Vec<(Ident, Id<TypeExpr>)>,
    consts: Vec<Id<Const>>,
    uses: Vec<som_ast::MethodUse>,
}

impl Parser<'_> {
    /// `impl Pair { … }`, or `impl Iterator for ListIntoIter { type Item = T; … }`: of every one, whatever its
    /// parameters are. `impl File<Open>` is of that one alone, and `impl Hash for [T; N] where T is Hash, N: usize`
    /// names the parameters itself. `impl<T is Hash>` says what that `where` does.
    pub(super) fn parse_impl(&mut self) -> Option<Impl> {
        self.expect(TokenKind::Impl, "an impl block")?;
        let params = self.parse_impl_params()?;
        // `impl i32 { … }`: methods for a built-in type.
        if !self.at(TokenKind::Ident) {
            let ty = self.parse_type()?;
            let target = self.type_as_path(ty);
            return self.parse_impl_body(params, None, target, (Vec::new(), None), Some(ty));
        }
        let first = self.parse_path("a struct or trait name")?;
        let first_args = self.parse_target_args()?;
        if !self.eat(TokenKind::For) {
            return self.parse_impl_body(params, None, first, first_args, None);
        }
        // `Iterator for ListIntoIter<T>`: what came first was the trait. `T?` is a type, not a
        // struct's name.
        let trait_ = Some((first, first_args.0));
        if self.at(TokenKind::Ident) && self.peek_nth(1) != TokenKind::Question {
            let target = self.parse_path("a struct name")?;
            let target_args = self.parse_target_args()?;
            return self.parse_impl_body(params, trait_, target, target_args, None);
        }
        // A type that isn't a struct: `bool`, `[T; N]`, `&T`, a slice's `[T]`.
        let ty = self.with_flag(|c| &mut c.impl_target, true, |p| p.parse_type())?;
        let target = self.type_as_path(ty);
        self.parse_impl_body(params, trait_, target, (Vec::new(), None), Some(ty))
    }

    /// The `<T is Hash>` of `impl<T is Hash>`, if it's there.
    fn parse_impl_params(&mut self) -> Option<Params> {
        let start = self.current_span();
        let mut params = Params { after: self.previous_span(), span: None, said: Vec::new() };
        if !self.eat(TokenKind::LessThan) {
            return Some(params);
        }
        params.said = self.parse_comma_list(TokenKind::GreaterThan, |p| {
            let start = p.current_span();
            let generic = p.parse_param_said("a parameter's name")?;
            Some((generic, p.span_from(&start)))
        })?;
        self.expect(TokenKind::GreaterThan, "a closing angle bracket for type parameters")?;
        params.span = Some(self.span_from(&start));
        Some(params)
    }

    /// An impl's header as written, after its `impl`: none for what an `@for` writes out, whose parts are from
    /// different places in the file.
    fn impl_header(
        &self,
        after: &Span,
        params: Option<Span>,
        args: Option<Span>,
        target_end: Span,
        said: &[(Generic, Span)],
    ) -> Option<ImplHeader> {
        let to = self.previous_span();
        let end = |span: &Span| span.start_offset + span.length;
        let parts = [Some(after), params.as_ref(), args.as_ref(), Some(&target_end), Some(&to)];
        let parts: Vec<&Span> = parts.into_iter().flatten().collect();
        let in_file = parts.is_sorted_by_key(|p| end(p))
            && parts.into_iter().chain(said.iter().map(|(_, span)| span)).all(|p| {
                p.source.identifier() == after.source.identifier() && (end(after)..=end(&to)).contains(&end(p))
            });
        in_file.then(|| ImplHeader {
            header: Span::from_range(end(after)..end(&to), to.source.clone()),
            params,
            args,
            target_end: end(&target_end),
            said: (said.iter())
                .map(|(g, span)| Said {
                    name: g.name.name.clone(),
                    span: span.clone(),
                    plain: g.ty.is_none() && g.bounds.is_empty() && g.signature.is_none(),
                    typed: g.ty.is_some(),
                })
                .collect(),
        })
    }

    /// `<T>` after what an impl is of, and where it is.
    fn parse_target_args(&mut self) -> Option<(Vec<Id<TypeExpr>>, Option<Span>)> {
        let start = self.current_span();
        let written = self.at(TokenKind::LessThan);
        let args = self.parse_type_args()?;
        Some((args, written.then(|| self.span_from(&start))))
    }

    /// A type that isn't a struct, named by its text, for showing.
    fn type_as_path(&self, ty: Id<TypeExpr>) -> Path {
        let span = self.ast.types.span(ty).clone();
        Path {
            segments: vec![Ident {
                name: span.get_text().as_ref().into(),
                span,
            }],
            written: None,
        }
    }

    /// An impl block's `{ … }`, after its header.
    fn parse_impl_body(
        &mut self,
        params: Params,
        trait_: Option<TraitRef>,
        target: Path,
        (target_args, args): (Vec<Id<TypeExpr>>, Option<Span>),
        target_ty: Option<Id<TypeExpr>>,
    ) -> Option<Impl> {
        self.check_attribute_impl(trait_.is_some() && target_ty.is_none(), &target);
        let target_end = self.previous_span();
        let mut each = params.said;
        each.extend(self.parse_where_said()?);
        let written = self.impl_header(&params.after, params.span, args, target_end, &each);
        let said = merged(each.into_iter().map(|(generic, _)| generic));
        let generics = self.attribute_for_generics(said.clone());
        let bare = target_ty.is_none()
            && target_args.is_empty()
            && !matches!(&target.segments[..], [only] if generics.iter().any(|g| g.name.name == only.name));
        let (attribute, optional) = self.attribute_of_impl();
        self.expect(TokenKind::OpenBrace, "an impl block")?;
        let mut members = Members::default();
        self.ctx.impl_block = true;
        self.ctx.seen_fields_of = (generics.iter())
            .filter(|g| g.bounds.iter().any(|b| b.on == som_ast::BoundOn::PubFields))
            .map(|g| g.name.name.clone())
            .collect();
        let outside = self.when.conditions.len();
        while !self.at_eof() {
            // The end of an `@if` among the members, or of the block.
            if self.at(TokenKind::CloseBrace) {
                if self.when.conditions.len() == outside {
                    break;
                }
                self.close_member_if()?;
                continue;
            }
            // `@if N >= 3 { pub prop z = … }`: members only some of the types have.
            if self.at_builtin(Builtin::If) {
                self.advance();
                let condition = self.parse_settled_condition()?;
                self.expect(TokenKind::OpenBrace, "`{` and the members")?;
                self.when.conditions.push(condition);
                self.when.frames.push((1, true));
                continue;
            }
            if self.at_item_for(true) {
                self.expand_for();
                continue;
            }
            if self.at_where() {
                self.parse_wheres();
                continue;
            }
            let start = self.current_span();
            self.visibility = self.parse_visibility();
            if trait_.is_some() && self.visibility != som_ast::Visibility::Private {
                self.not_in_trait_impl(start, trait_.as_ref().map(|(t, _)| t));
            }
            self.parse_impl_member(&mut members)?;
            let defaults = std::mem::take(&mut self.default_funcs);
            match trait_.is_some() {
                true => self.no_defaults_in_trait_impl(&members, defaults),
                false => members.methods.extend(defaults),
            }
        }
        self.ctx.impl_block = false;
        self.ctx.seen_fields_of.clear();
        self.expect(TokenKind::CloseBrace, "a closing brace after impl block")?;
        let close = self.previous_span();
        // Every method is generic over the impl's parameters, ahead of its own.
        for &method in &members.methods {
            let own = std::mem::take(&mut self.ast.funcs.get_mut(method).generics);
            self.ast.funcs.get_mut(method).generics = generics.iter().cloned().chain(own).collect();
        }
        Some(Impl {
            target,
            target_args,
            target_ty,
            bare,
            wheres: said,
            trait_,
            types: members.types,
            generics,
            methods: members.methods,
            consts: members.consts,
            uses: members.uses,
            close,
            attribute,
            optional,
            written,
        })
    }

    /// `pub fn next` in `impl Iterator for Range`: how a trait's methods are called is the
    /// trait's to say.
    fn not_in_trait_impl(&mut self, start: som_base::Span, trait_: Option<&Path>) {
        let span = start.merge(&self.previous_span());
        let trait_ = trait_.map_or(String::new(), |t| t.to_string());
        self.error(
            span,
            msg![code("pub"), " on a method of a trait's impl"],
            label(msg![
                "whether values can call it is up to ",
                code(trait_)
            ]).advice("take this out"),
            None,
        );
    }

    /// `fn scale(&self, by: i32 = 2)` in `impl Scale for Box`: what a call can leave out is the
    /// trait's to say, as it's called without knowing the type.
    fn no_defaults_in_trait_impl(&mut self, members: &Members, defaults: Vec<Id<Func>>) {
        for &default in &defaults {
            let value = self.ast.funcs[default].body.expect("a default is a value");
            let span = self.ast.exprs.span(value).clone();
            self.error_at(
                span,
                "a default on a method of a trait's impl",
                label("a default is written in the trait, for every type").advice("take this out"),
            );
        }
        if let (false, Some(&method)) = (defaults.is_empty(), members.methods.last()) {
            for param in &mut self.ast.funcs.get_mut(method).params {
                param.default = None;
            }
        }
    }

    /// The `}` of an `@if` among the members, at it, and an `else` or `else @if` after it.
    fn close_member_if(&mut self) -> Option<()> {
        self.advance();
        let (count, conditional) = self.when.frames.pop().unwrap_or((0, false));
        let kept = self.when.conditions.len() - count;
        let mut frame: Vec<_> = self.when.conditions.drain(kept..).collect();
        if !self.at(TokenKind::Else) {
            return Some(());
        }
        let else_span = self.current_span();
        self.advance();
        if !conditional {
            self.error_at(
                else_span,
                msg!["an ", code("else"), " after an ", code("else")],
                msg!["nothing is left for it"],
            );
        }
        // `else`: where the conditions before it don't hold.
        if conditional && let Some(last) = frame.pop() {
            let span = self.ast.exprs.span(last).clone();
            frame.push(self.ast.exprs.alloc(Expr::Not(last), span));
        }
        // `else @if M >= 3 {`: and where this one does.
        let conditional = self.at_builtin(Builtin::If);
        if conditional {
            self.advance();
            frame.push(self.parse_settled_condition()?);
        }
        self.expect(TokenKind::OpenBrace, "`{` and the members")?;
        self.when.frames.push((frame.len(), conditional));
        self.when.conditions.extend(frame);
        Some(())
    }

    /// A method, property, associated type or constant, after who can see it.
    fn parse_impl_member(&mut self, members: &mut Members) -> Option<()> {
        // `pub use Vec3::{mix, clamp};`: the methods a distinct type has of the one it's like.
        if self.eat(TokenKind::Use) {
            let mut segments = vec![self.parse_ident("the type whose methods it uses")?];
            while self.eat(TokenKind::DoubleColon) {
                if self.at(TokenKind::OpenBrace) {
                    break;
                }
                segments.push(self.parse_ident("the type whose methods it uses")?);
            }
            self.expect(TokenKind::OpenBrace, "`{` and the methods it uses")?;
            let names =
                self.parse_comma_list(TokenKind::CloseBrace, |p| p.parse_ident("a method"))?;
            self.expect(TokenKind::CloseBrace, "`}` after the methods")?;
            self.expect_terminator("a semicolon after the methods")?;
            members.uses.push(som_ast::MethodUse {
                from: som_ast::Path { segments, written: None },
                names,
            });
            return Some(());
        }
        // `type Item = &T;`
        if self.eat(TokenKind::Type) {
            let Some(name) = self.parse_ident("an associated type name") else {
                self.recover(RecoveryLevel::Member);
                return Some(());
            };
            self.expect(TokenKind::Equals, "`=` and the type")?;
            let ty = self.parse_type()?;
            self.expect_terminator("a semicolon after the type")?;
            members.types.push((name, ty));
        } else if self.at_const(0) {
            match self.parse_const() {
                Some(id) => members.consts.push(id),
                None => self.recover(RecoveryLevel::Member),
            }
        } else if self.at_fn() || self.at(TokenKind::Prop) || self.c_style_fn(0) {
            match self.parse_function() {
                Some(id) => members.methods.push(id),
                None => self.recover(RecoveryLevel::Member),
            }
        } else {
            self.error_missing("missing a method declaration", "a method declaration");
            self.recover(RecoveryLevel::Member);
        }
        Some(())
    }

    /// `trait Iterator { type Item; fn next(self: &mut Self) -> Item?; }`. A method without a
    /// body ends in `;`.
    pub(super) fn parse_trait(&mut self) -> Option<Id<Trait>> {
        let wheres = std::mem::take(&mut self.wheres);
        let doc = wheres.doc.or_else(|| self.doc_comment());
        if let Some((on, span)) = &wheres.attribute_on
            && on.fields
        {
            self.error_at(
                span.clone(),
                "a trait can't be an attribute of a field",
                "it marks a type, for the impls of an `@for` over it; a struct can be a field's",
            );
        }
        let visibility = std::mem::take(&mut self.visibility);
        let start = self.current_span();
        self.expect(TokenKind::Trait, "a trait declaration")?;
        let name = self.parse_ident("a trait name")?;
        let generics = self.parse_generics(true)?;
        // `trait IndexMut: Index`
        let mut supers = Vec::new();
        if self.eat(TokenKind::Colon) {
            loop {
                supers.push(self.parse_path("a trait name")?);
                if !self.eat(TokenKind::Plus) {
                    break;
                }
            }
        }
        self.expect(TokenKind::OpenBrace, "the trait's methods")?;
        self.trait_supers = supers.clone();
        let mut types = Vec::new();
        let mut aliases = Vec::new();
        let mut methods = Vec::new();
        let mut defaults = Vec::new();
        self.ctx.impl_block = true;
        while !self.at(TokenKind::CloseBrace) && !self.at_eof() {
            if self.at(TokenKind::Type) {
                let doc = self.doc_comment();
                self.advance();
                let Some(name) = self.parse_ident("an associated type name") else {
                    self.recover(RecoveryLevel::Member);
                    continue;
                };
                // `type Predicate = fn(&Self::Item) -> bool;`: the trait's own name for a type.
                if self.eat(TokenKind::Equals) {
                    let ty = self.parse_type()?;
                    self.expect_terminator("a semicolon after the type")?;
                    aliases.push(TraitAlias { doc, name, ty });
                    continue;
                }
                self.expect_terminator("a semicolon after the type")?;
                types.push(AssocType { doc, name });
            } else if self.at_where() {
                self.parse_wheres();
            } else if self.at_fn()
                || self.at(TokenKind::Prop)
                || self.at(TokenKind::Pub)
                || self.at(TokenKind::Mod)
                || self.at(TokenKind::Pkg)
            {
                match self.parse_trait_method(&name, &generics) {
                    Some(id) => {
                        methods.push(id);
                        defaults.append(&mut self.default_funcs);
                    }
                    None => self.recover(RecoveryLevel::Member),
                }
            } else {
                self.error_missing(
                    "missing a method or `type` declaration",
                    "a method or associated type",
                );
                self.recover(RecoveryLevel::Member);
            }
        }
        self.ctx.impl_block = false;
        self.expect(TokenKind::CloseBrace, "a closing brace after the trait")?;
        let span = self.span_from(&start);
        let t = Trait {
            doc,
            visibility,
            name,
            generics,
            types,
            aliases,
            supers,
            methods,
            defaults,
            attribute_on: wheres.attribute_on.map(|(on, _)| on),
        };
        Some(self.ast.traits.alloc(t, span))
    }

    /// A trait's method: a signature ending in `;`, or with a body. It's generic over `Self`,
    /// the type implementing it, then the trait's generics, then its own.
    fn parse_trait_method(
        &mut self,
        trait_name: &Ident,
        trait_generics: &[Generic],
    ) -> Option<Id<Func>> {
        let super::attrs::Attrs {
            doc,
            requires,
            ensures,
            calls,
            effects,
            test,
            draft,
            task,
        } = self.take_wheres();
        let start = self.current_span();
        // `pub fn next`: called on values too. A trait's methods are as visible as the trait,
        // so `mod` and `lib` mean nothing here.
        let on_values = self.eat(TokenKind::Pub);
        if self.at(TokenKind::Mod) || self.at(TokenKind::Pkg) {
            self.error(
                self.current_span(),
                msg![code(self.peek().to_string()), " on a trait's method"],
                msg![
                    "a trait's methods are as visible as the trait; ",
                    code("pub"),
                    " lets values call it with ",
                    code("."),
                ],
                None,
            );
            self.advance();
        }
        let prop = self.eat(TokenKind::Prop);
        if prop && self.at(TokenKind::Mut) {
            self.error_at(
                self.current_span(),
                msg![code("prop mut"), " in a trait"],
                msg!["a trait's property is only read: what it names is up to each implementation"],
            );
            self.advance();
        }
        if !prop {
            self.expect_fn("a method declaration")?;
        }
        let name = self.parse_ident("a method name")?;
        let generics_at = self.pos;
        let own = self.parse_generics(false)?;
        let (mut params, variadic) = match prop {
            true => (self.prop_params(&name)?, false),
            false => self.parse_params(false)?,
        };
        let defaults = std::mem::take(&mut self.param_defaults);
        let mut returns = if self.void_return() {
            None
        } else if self.eat(TokenKind::Arrow) || prop && self.eat(TokenKind::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };
        if self.ident_ahead(0) == Some(som_lang::YIELDS_KEYWORD) {
            self.error_not_a_method();
        }
        let mut body = match self.eat(TokenKind::Semicolon) || !self.at_any(&[TokenKind::OpenBrace, TokenKind::Equals]) {
            true => None,
            false => {
                let body = self.parse_body("method")?;
                if returns.is_some() {
                    self.settled_tail_returns(body);
                }
                Some(body)
            }
        };
        if let Some(task) = task {
            let plain = requires.is_empty() && ensures.is_empty() && calls.is_empty() && effects.is_empty();
            self.check_task_function(&task, prop, test || !plain);
            self.make_task(&name, &mut params, &mut returns, &mut body);
        }
        let this = Generic {
            name: Ident {
                name: som_lang::SELF_TYPE.into(),
                span: trait_name.span.clone(),
            },
            ty: None,
            default: None,
            from: None,
            signature: None,
            bounds: std::iter::once(Path {
                segments: vec![trait_name.clone()],
                written: None,
            })
            .chain(self.trait_supers.iter().cloned())
            .map(Bound::of)
            .collect(),
        };
        // The defaults are the trait's: a method's copies don't have them.
        let shared: Vec<Generic> = std::iter::once(this)
            .chain(trait_generics.iter().map(|g| Generic {
                default: None,
                ..g.clone()
            }))
            .collect();
        let span = self.span_from(&start);
        self.default_funcs =
            self.param_default_funcs(defaults, &name, generics_at, &[], &mut params);
        for &default in &self.default_funcs {
            let own = std::mem::take(&mut self.ast.funcs.get_mut(default).generics);
            self.ast.funcs.get_mut(default).generics = shared.iter().cloned().chain(own).collect();
        }
        let generics = shared.into_iter().chain(own).collect();
        let func = Func {
            generics,
            params,
            returns,
            body,
            variadic,
            in_trait: true,
            on_values,
            prop,
            requires,
            ensures,
            calls,
            effects,
            test,
            draft,
            when: self.when.conditions.clone(),
            // As visible as the trait.
            ..signature(doc, som_ast::Visibility::Public, name)
        };
        Some(self.ast.funcs.alloc(func, span))
    }
}
