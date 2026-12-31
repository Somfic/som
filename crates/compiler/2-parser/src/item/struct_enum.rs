use som_ast::{
    Arm, Expr, Field, Id, Ident, Path, Pattern, PatternFields, Struct, TypeExpr, Variant, VariantKind,
    VariantValue, Visibility,
};
use som_base::message::code;
use som_base::{Fix, Span, advice, label, msg};
use som_lexer::TokenKind;

use crate::Parser;
use crate::grammar::VISIBILITY;
use crate::ty::primitive;

/// `= value` after a field's type: the value, and the type read again, as the type its
/// function gives, whose generics are its own.
struct FieldDefault {
    field: usize,
    value: Id<som_ast::Expr>,
    ty: Id<som_ast::TypeExpr>,
}

/// A method written among a struct's fields: all of it, where it starts with the space
/// before it, and its header, up to its name.
struct MemberMethod {
    span: Span,
    from: Span,
    header: Span,
}

impl Parser<'_> {
    /// `struct Point { x: i32, y: i32 }`, or `extern struct Sqlite3;`: a struct only C
    /// sees inside, used through handles to one.
    pub(super) fn parse_struct(&mut self) -> Option<Id<Struct>> {
        // Its `@contract`s, with the `///` comment above them.
        let wheres = std::mem::take(&mut self.wheres);
        let doc = wheres.doc.or_else(|| self.doc_comment());
        let visibility = std::mem::take(&mut self.visibility);
        let start = self.current_span();
        let handle = self.eat(TokenKind::Extern);
        self.expect_struct("a struct declaration")?;
        let name = self.parse_ident("a struct name")?;
        let generics = self.parse_generics(true)?;
        let (fields, defaults) = match handle {
            true => {
                self.expect_terminator("a semicolon after an extern struct")?;
                (Vec::new(), Vec::new())
            }
            false => self.parse_struct_fields(&name.name, &generics, &wheres.attributes)?,
        };
        let span = self.span_from(&start);
        let s = Struct {
            doc,
            visibility,
            name,
            generics,
            fields,
            variants: None,
            value_ty: None,
            // A handle is just a pointer, so copying it copies nothing C owns.
            copy: handle,
            handle,
            attributes: wheres.attributes,
            attribute_on: wheres.attribute_on.map(|(on, _)| on),
        };
        let close = span.clone();
        let id = self.ast.structs.alloc(s, span);
        let mut methods = self.always_methods(id, wheres.always);
        methods.extend(self.default_methods(id, defaults));
        if self.ast.structs[id].attribute_on.is_some() {
            methods.push(self.attribute_new(id));
        }
        if !methods.is_empty() {
            self.hidden_impl(id, methods, close);
        }
        Some(id)
    }

    /// `about: string = ""`: each default as a function of its own, which nothing can name,
    /// in an `impl` with the struct's generics, returning the field's type. The field knows it.
    fn default_methods(
        &mut self,
        id: Id<Struct>,
        defaults: Vec<FieldDefault>,
    ) -> Vec<Id<som_ast::Func>> {
        let generics = self.ast.structs[id].generics.clone();
        let mut methods = Vec::new();
        for default in defaults {
            let span = self.ast.exprs.span(default.value).clone();
            let field = &self.ast.structs[id].fields[default.field];
            let ident = Ident {
                name: som_lang::default_name(&field.name.name).into(),
                span: field.name.span.clone(),
            };
            let mut func = super::signature(None, Visibility::Private, ident);
            func.generics = generics.clone();
            func.returns = Some(default.ty);
            func.body = Some(default.value);
            let method = self.ast.funcs.alloc(func, span);
            self.ast.structs.get_mut(id).fields[default.field].default = Some(method);
            methods.push(method);
        }
        methods
    }

    /// `@contract .len <= .mem.capacity` above `struct List<T>`: each condition as a property
    /// of its own, which nothing can name, `@contract0`, for an `impl` with the struct's generics.
    fn always_methods(
        &mut self,
        id: Id<Struct>,
        conditions: Vec<Id<som_ast::Expr>>,
    ) -> Vec<Id<som_ast::Func>> {
        let generics = self.ast.structs[id].generics.clone();
        let mut methods = Vec::new();
        for (i, condition) in conditions.into_iter().enumerate() {
            let span = self.ast.exprs.span(condition).clone();
            let ident = som_ast::Ident {
                name: format!("{}{i}", som_lang::Builtin::Contract.name()).into(),
                span: span.clone(),
            };
            let this = self.self_type_in(Some(false), span.clone());
            let bool = self.ast.types.alloc(
                som_ast::TypeExpr::Primitive(som_lang::Primitive::Bool),
                span.clone(),
            );
            let param = som_ast::Param {
                name: som_ast::Ident {
                    name: som_lang::SELF_VALUE.into(),
                    span: span.clone(),
                },
                ty: Some(this),
                out: false,
                mutable: false,
                default: None,
            };
            let mut func = super::signature(None, som_ast::Visibility::Private, ident);
            func.generics = generics.clone();
            func.params = vec![param];
            func.returns = Some(bool);
            func.body = Some(condition);
            func.prop = true;
            methods.push(self.ast.funcs.alloc(func, span));
        }
        methods
    }

    /// An `impl` with the struct's generics, for the functions the parser made of it.
    fn hidden_impl(&mut self, id: Id<Struct>, methods: Vec<Id<som_ast::Func>>, close: Span) {
        self.hidden_impl_of(id, None, methods, close);
    }

    fn hidden_impl_of(
        &mut self,
        id: Id<Struct>,
        trait_: Option<super::impl_trait::TraitRef>,
        methods: Vec<Id<som_ast::Func>>,
        close: Span,
    ) {
        let name = self.ast.structs[id].name.clone();
        let generics = self.ast.structs[id].generics.clone();
        let target_args = (generics.iter())
            .map(|g| {
                let path = som_ast::Path {
                    segments: vec![g.name.clone()],
                    written: None,
                };
                self.ast.types.alloc(
                    som_ast::TypeExpr::Named {
                        path,
                        args: Vec::new(),
                    },
                    g.name.span.clone(),
                )
            })
            .collect();
        self.add_item(som_ast::Item::Impl(som_ast::Impl {
            target: som_ast::Path {
                segments: vec![name],
                written: None,
            },
            target_args,
            target_ty: None,
            bare: false,
            wheres: Vec::new(),
            trait_,
            types: Vec::new(),
            generics,
            methods,
            consts: Vec::new(),
            uses: Vec::new(),
            close,
            attribute: None,
            written: None,
            optional: false,
        }));
    }

    /// `{ x: i32, y: i32 }`. Methods written among the fields, as in another language's
    /// class, are skipped and reported, to move to an `impl` block.
    fn parse_struct_fields(
        &mut self,
        name: &str,
        generics: &[som_ast::Generic],
        attributes: &[som_ast::Attribute],
    ) -> Option<(Vec<Field>, Vec<FieldDefault>)> {
        self.expect(TokenKind::OpenBrace, "a list of struct fields")?;
        let mut methods = Vec::new();
        let mut constructor = false;
        let mut fields = Vec::new();
        let mut defaults = Vec::new();
        while !self.at(TokenKind::CloseBrace) && !self.at_eof() {
            if self.at_builtin(som_lang::Builtin::For) {
                self.expand_for_in_list();
                continue;
            }
            if let Some((is_constructor, name_at)) = self.member_method(name) {
                let start = self.current_span();
                let header = start.merge(&self.span_ahead(name_at));
                let from = self.previous_span().after();
                self.skip_member();
                constructor |= is_constructor;
                methods.push(MemberMethod {
                    span: self.span_from(&start),
                    from,
                    header,
                });
                continue;
            }
            let before = self.pos;
            let (field, separated, default) = self.parse_field(name, generics, attributes)?;
            if let Some((value, ty)) = default {
                defaults.push(FieldDefault {
                    field: fields.len(),
                    value,
                    ty,
                });
            }
            fields.push(field);
            if self.pos == before {
                return None;
            }
            if !separated && !self.list_continues(TokenKind::CloseBrace) {
                break;
            }
        }
        let close = self.current_span();
        self.expect(TokenKind::CloseBrace, "a closing brace after struct fields")?;
        if !methods.is_empty() {
            self.methods_in_struct(name, &methods, constructor, &close);
        }
        Some((fields, defaults))
    }

    /// A struct field, `name: Type` or `name: Type = default`, or another language's
    /// `Type name;`, reported and read as the `name: Type,` it means. Whether that took its
    /// separator, the `;`, along, and the default's value and type read again.
    #[allow(clippy::type_complexity)]
    fn parse_field(
        &mut self,
        owner: &str,
        owner_generics: &[som_ast::Generic],
        owner_attributes: &[som_ast::Attribute],
    ) -> Option<(Field, bool, Option<(Id<som_ast::Expr>, Id<som_ast::TypeExpr>)>)> {
        let doc = self.doc_comment();
        let mut attributes = Vec::new();
        while self.at_derive() {
            attributes.push(self.parse_attribute()?);
        }
        let visibility = self.parse_visibility();
        let type_first = (self.at(TokenKind::Ident) || primitive(self.peek()).is_some())
            && self.peek_nth(1) == TokenKind::Ident
            && matches!(
                self.peek_nth(2),
                TokenKind::Semicolon | TokenKind::Comma | TokenKind::CloseBrace
            );
        if !type_first {
            // `0: A`: a field by its position, as a tuple's are.
            let name = match self.at(TokenKind::Int) {
                true => {
                    let token = self.peek_token().clone();
                    self.advance();
                    Ident {
                        name: token.text.clone(),
                        span: token.span,
                    }
                }
                false => self.parse_ident("a struct field name")?,
            };
            self.expect(TokenKind::Colon, "a struct field type")?;
            let ty_at = self.pos;
            self.inline_enum = Some(InlineEnum::of_field(owner, owner_generics, owner_attributes, &name, visibility, &doc));
            let ty = self.parse_type();
            let inline = self.inline_enum.take();
            let ty = ty?;
            let default = match self.eat(TokenKind::Equals) {
                true => {
                    let value = self.parse_expr()?;
                    // The function's own copy of the type: its generics are the impl's.
                    let end = self.pos;
                    self.pos = ty_at;
                    self.inline_enum = inline;
                    let returns = self.parse_type();
                    self.inline_enum = None;
                    self.pos = end;
                    Some((value, returns?))
                }
                false => None,
            };
            let field = Field {
                doc,
                visibility,
                name,
                ty,
                attributes,
                default: None,
            };
            return Some((field, false, default));
        }
        let start = self.current_span();
        let ty = self.parse_type()?;
        let ty_text = self.span_from(&start).get_text();
        let name = self.parse_ident("a struct field name")?;
        let separated = self.eat(TokenKind::Semicolon) || self.eat(TokenKind::Comma);
        let span = self.span_from(&start);
        let fixed = format!(
            "{}: {ty_text}{}",
            name.name,
            if separated { "," } else { "" }
        );
        self.report(
            span.clone(),
            msg!["som writes a field's name first, then its type"],
            advice(msg!["write it ", code(&fixed)]),
            Some(Fix::change_to(span, fixed)),
        );
        let field = Field {
            doc,
            visibility,
            name,
            ty,
            attributes,
            default: None,
        };
        Some((field, separated, None))
    }

    /// At a method among a struct's fields, as in another language's class: `fn area(…)`,
    /// `int area(…)`, or a constructor, `Point(…)`, after any modifiers. Whether it's a
    /// constructor, and how many tokens ahead its name is.
    fn member_method(&self, struct_name: &str) -> Option<(bool, usize)> {
        let mut at = 0;
        while VISIBILITY.contains(&self.peek_nth(at)) || self.foreign_modifier(at).is_some() {
            at += 1;
        }
        if self.ident_ahead(at) == Some(struct_name)
            && self.peek_nth(at + 1) == TokenKind::OpenParen
        {
            return Some((true, at));
        }
        (self.peek_nth(at) == TokenKind::Fn || self.foreign_fn(at) || self.c_style_fn(at))
            .then_some((false, at + 1))
    }

    /// Skips a member up to the end of its body, `{ … }`, or its `;`.
    fn skip_member(&mut self) {
        let mut depth = 0usize;
        while !self.at_eof() {
            match self.peek() {
                TokenKind::OpenParen | TokenKind::OpenBracket => depth += 1,
                TokenKind::CloseParen | TokenKind::CloseBracket => depth = depth.saturating_sub(1),
                TokenKind::Semicolon if depth == 0 => {
                    self.advance();
                    return;
                }
                TokenKind::OpenBrace if depth == 0 => {
                    self.skip_braces();
                    return;
                }
                // The struct's own `}`: a body never came.
                TokenKind::CloseBrace if depth == 0 => return,
                _ => {}
            }
            self.advance();
        }
    }

    /// Reports `methods` written among struct `name`'s fields. The fix moves them, as they
    /// are, to an `impl` block after the struct's closing brace, `close`.
    fn methods_in_struct(
        &mut self,
        name: &str,
        methods: &[MemberMethod],
        constructor: bool,
        close: &Span,
    ) {
        let mut edits = Vec::new();
        let mut moved = Vec::new();
        for method in methods {
            let removed = Span {
                end: method.span.end,
                length: method.span.start_offset + method.span.length - method.from.start_offset,
                ..method.from.clone()
            };
            edits.push((removed, String::new()));
            moved.push(format!("    {}", method.span.get_text()));
        }
        let block = format!("\n\nimpl {name} {{\n{}\n}}", moved.join("\n\n"));
        edits.push((close.after(), block));
        let hint = if constructor {
            msg![
                "a constructor is a function returning the struct: ",
                code(format!("fn new(…) -> {name} {{ {name} {{ … }} }}"))
            ]
        } else {
            msg![
                "a method takes ",
                code("self"),
                ", ",
                code("&self"),
                " or ",
                code("&mut self")
            ]
        };
        let fix = Fix {
            title: msg!["move them to ", code(format!("impl {name}"))],
            edits,
        };
        self.report(
            methods[0].header.clone(),
            msg![
                "a struct holds only its fields: methods go in ",
                code(format!("impl {name} {{ … }}"))
            ],
            hint,
            Some(fix),
        );
    }

    /// `enum Shape { Circle(f32), Rect { w: f32, h: f32 }, Empty }`, or one whose variants have
    /// values, `enum Key: i32 { W = 87 }`.
    pub(super) fn parse_enum(&mut self) -> Option<Id<Struct>> {
        let wheres = std::mem::take(&mut self.wheres);
        let doc = wheres.doc.or_else(|| self.doc_comment());
        let visibility = std::mem::take(&mut self.visibility);
        let start = self.current_span();
        self.expect(TokenKind::Enum, "an enum declaration")?;
        let name = self.parse_ident("an enum name")?;
        let generics = self.parse_generics(true)?;
        let attribute_on = wheres.attribute_on.map(|(on, _)| on);
        self.parse_enum_rest(start, doc, visibility, name, generics, wheres.attributes, attribute_on)
    }

    /// `enum { Http, Https }`, the type of a struct's field, at its `enum`: an enum of its own,
    /// named after the struct and the field, `Url::Scheme` for `Url`'s `scheme`.
    pub(crate) fn parse_inline_enum(&mut self) -> Option<TypeExpr> {
        let start = self.current_span();
        let Some(mut inline) = self.inline_enum.take() else {
            self.error_at(
                start,
                "an enum can't be written here",
                label(msg![
                    "only a struct's field can have one as its type, ",
                    code("scheme: enum { Http, Https }")
                ]).advice(msg![
                    "give this one a name, in an ",
                    code("enum"),
                    " of its own"
                ]),
            );
            // Past its variants, which are nobody's.
            while !self.at_eof() && !self.at(TokenKind::OpenBrace) {
                self.advance();
            }
            let mut depth = 0;
            loop {
                match self.peek() {
                    TokenKind::OpenBrace => depth += 1,
                    TokenKind::CloseBrace => depth -= 1,
                    TokenKind::Eof => break,
                    _ => {}
                }
                self.advance();
                if depth == 0 {
                    break;
                }
            }
            return Some(TypeExpr::Infer);
        };
        let generics = self.generics_ahead(&inline.generics);
        let args = (generics.iter())
            .map(|g| {
                let path = Path { segments: vec![Ident { name: g.name.name.clone(), span: start.clone() }], written: None };
                self.ast.types.alloc(TypeExpr::Named { path, args: Vec::new() }, start.clone())
            })
            .collect();
        let named = TypeExpr::Named {
            path: Path { segments: vec![inline.name.clone()], written: None },
            args,
        };
        // The type read again, for the field's default.
        if let Some(&(_, end)) = inline.read.iter().find(|(at, _)| *at == self.pos) {
            self.pos = end;
            self.inline_enum = Some(inline);
            return Some(named);
        }
        let at = self.pos;
        self.advance();
        if self.at(TokenKind::Ident) {
            self.error_at(
                self.current_span(),
                "an enum written as a field's type has no name of its own",
                label(msg!["it's ", code(inline.name.name.to_string()), ", after the field"]).advice(msg!["leave this out"]),
            );
            self.advance();
        }
        // From the field's name, where a `pub` for it would go.
        let start = inline.name.span.clone();
        let generics = generics.iter().map(|g| crate::impls::inherited(self.ast, g, None)).collect();
        let id = self.parse_enum_rest(
            start,
            inline.doc.clone(),
            inline.visibility,
            inline.name.clone(),
            generics,
            inline.attributes.clone(),
            None,
        )?;
        self.add_item(som_ast::Item::Struct(id));
        inline.read.push((at, self.pos));
        self.inline_enum = Some(inline);
        Some(named)
    }

    /// Those of a struct's `generics` that the `enum { … }` here names, or that what those have to be names.
    fn generics_ahead(&self, generics: &[som_ast::Generic]) -> Vec<som_ast::Generic> {
        if generics.is_empty() {
            return Vec::new();
        }
        let mut named = vec![false; generics.len()];
        let mut depth = 0;
        for at in 0.. {
            match self.peek_nth(at) {
                TokenKind::OpenBrace => depth += 1,
                TokenKind::CloseBrace if depth <= 1 => break,
                TokenKind::CloseBrace => depth -= 1,
                TokenKind::Eof => break,
                TokenKind::Ident => {
                    if let Some(i) = generics.iter().position(|g| Some(&*g.name.name) == self.ident_ahead(at)) {
                        named[i] = true;
                    }
                }
                _ => {}
            }
        }
        // `T is Into<U>`: with `T`, `U` too.
        while let Some(more) = (0..generics.len()).find(|&i| {
            !named[i]
                && (generics.iter().zip(&named))
                    .any(|(g, &taken)| taken && crate::impls::says(self.ast, g, &generics[i].name.name))
        }) {
            named[more] = true;
        }
        (generics.iter().zip(named)).filter(|(_, named)| *named).map(|(g, _)| g.clone()).collect()
    }

    /// An enum from what's after its name and generics: `: i32 { W = 87 }`.
    #[allow(clippy::too_many_arguments)]
    fn parse_enum_rest(
        &mut self,
        start: Span,
        doc: Option<String>,
        visibility: Visibility,
        name: Ident,
        generics: Vec<som_ast::Generic>,
        attributes: Vec<som_ast::Attribute>,
        attribute_on: Option<som_ast::AttributeTargets>,
    ) -> Option<Id<Struct>> {
        let header = start.merge(&self.previous_span());
        let values = match self.eat(TokenKind::Colon) {
            true => Some(self.parse_value_type(&name)?),
            false => None,
        };
        self.expect(TokenKind::OpenBrace, "a list of enum variants")?;
        self.expand_fors_within();
        let outer_facts = std::mem::take(&mut self.variant_facts);
        let outer_defaults = std::mem::take(&mut self.variant_defaults);
        let outer_values = std::mem::replace(&mut self.variant_values, values);
        let variants = self.parse_comma_list(TokenKind::CloseBrace, |p| p.parse_variant());
        let facts = std::mem::replace(&mut self.variant_facts, outer_facts);
        let defaults = std::mem::replace(&mut self.variant_defaults, outer_defaults);
        let values = std::mem::replace(&mut self.variant_values, outer_values);
        let variants = variants?;
        self.expect(TokenKind::CloseBrace, "a closing brace after the variants")?;
        self.check_variant_values(&name, &header, &variants, values.as_ref());
        // Variants that hold nothing are just a number.
        let copy = variants.iter().all(|v| v.fields.is_empty());
        let span = self.span_from(&start);
        let s = Struct {
            doc,
            visibility,
            name,
            generics,
            fields: Vec::new(),
            variants: Some(variants),
            value_ty: values.as_ref().map(|v| v.ty),
            copy,
            handle: false,
            attributes,
            attribute_on,
        };
        let close = span.clone();
        let id = self.ast.structs.alloc(s, span);
        if facts.iter().any(|f| !f.is_empty()) {
            self.variant_facts_impl(id, facts, close.clone());
        }
        if defaults.iter().any(|d| !d.is_empty()) {
            self.variant_default_methods(id, defaults, close);
        }
        if let Some(values) = values {
            self.variant_values_impl(id, values);
        }
        Some(id)
    }

    /// `Git { url: string, at: string = "main" }`: each default as a function of the enum's, which
    /// nothing can name, `@default Git.at`, in an `impl` with the enum's generics, returning the
    /// field's type. The field knows it.
    fn variant_default_methods(
        &mut self,
        id: Id<Struct>,
        defaults: Vec<Vec<(usize, Id<som_ast::Expr>, Id<som_ast::TypeExpr>)>>,
        close: Span,
    ) {
        let generics = self.ast.structs[id].generics.clone();
        let mut methods = Vec::new();
        for (variant, defaults) in defaults.into_iter().enumerate() {
            for (field, value, returns) in defaults {
                let span = self.ast.exprs.span(value).clone();
                let named = &self.ast.structs[id].variants()[variant];
                let ident = Ident {
                    name: som_lang::default_name(&format!("{}.{}", named.name.name, named.fields[field].name.name)).into(),
                    span: named.fields[field].name.span.clone(),
                };
                let mut func = super::signature(None, Visibility::Private, ident);
                func.generics = generics.clone();
                func.returns = Some(returns);
                func.body = Some(value);
                let method = self.ast.funcs.alloc(func, span);
                let variants = self.ast.structs.get_mut(id).variants.as_mut().expect("an enum");
                variants[variant].fields[field].default = Some(method);
                methods.push(method);
            }
        }
        self.hidden_impl(id, methods, close);
    }

    /// `@contract .register < 16` above `Set(register: u8, value: u8)`: each condition as a
    /// function of the enum's, which nothing can name, `@contract.Set.0(register: u8, value:
    /// u8) -> bool`, in an `impl` with the enum's generics.
    fn variant_facts_impl(
        &mut self,
        id: Id<Struct>,
        facts: Vec<Vec<Id<som_ast::Expr>>>,
        close: Span,
    ) {
        let name = self.ast.structs[id].name.clone();
        let generics = self.ast.structs[id].generics.clone();
        if !generics.is_empty() {
            let span = self.ast.exprs.span(facts.iter().flatten().next().copied().unwrap()).clone();
            self.error_at(
                span,
                msg![code("@contract"), " above a variant isn't for a generic enum yet"],
                msg!["only an enum with no type parameters"],
            );
            return;
        }
        let variants = self.ast.structs[id].variants().to_vec();
        let mut methods = Vec::new();
        for (variant, conditions) in variants.iter().zip(facts) {
            for (i, condition) in conditions.into_iter().enumerate() {
                let span = self.ast.exprs.span(condition).clone();
                let ident = Ident {
                    name: variant.fact_name(i).into(),
                    span: span.clone(),
                };
                let bool = self.ast.types.alloc(
                    som_ast::TypeExpr::Primitive(som_lang::Primitive::Bool),
                    span.clone(),
                );
                let mut func = super::signature(None, Visibility::Private, ident);
                func.params = (variant.fields.iter())
                    .map(|field| som_ast::Param {
                        name: field.name.clone(),
                        ty: Some(field.ty),
                        out: false,
                        mutable: false,
                        default: None,
                    })
                    .collect();
                func.returns = Some(bool);
                func.body = Some(condition);
                methods.push(self.ast.funcs.alloc(func, span));
            }
        }
        self.add_item(som_ast::Item::Impl(som_ast::Impl {
            target: som_ast::Path {
                segments: vec![name],
                written: None,
            },
            target_args: Vec::new(),
            target_ty: None,
            bare: false,
            wheres: Vec::new(),
            trait_: None,
            types: Vec::new(),
            generics,
            methods,
            consts: Vec::new(),
            uses: Vec::new(),
            close,
            attribute: None,
            written: None,
            optional: false,
        }));
    }

    /// `@contract .register < 16`, each line of them, above a variant: what's always so of what
    /// it holds.
    fn parse_variant_facts(&mut self) -> Option<Vec<Id<som_ast::Expr>>> {
        let mut facts = Vec::new();
        while self.at_builtin(som_lang::Builtin::Contract) {
            self.advance();
            let was = std::mem::replace(&mut self.ctx.variant_fact, true);
            let fact = self.parse_expr();
            self.ctx.variant_fact = was;
            facts.push(fact?);
        }
        Some(facts)
    }

    /// The type after the `:` of `enum Key: i32`, read once for each place it's written out in.
    fn parse_value_type(&mut self, name: &Ident) -> Option<ValueType> {
        let colon = self.previous_span();
        let at = self.pos;
        let ty = self.parse_type()?;
        let of = self.again(at, |p| p.parse_type())?;
        let returns = self.again(at, |p| p.parse_type())?;
        let int = match self.ast.types[ty] {
            TypeExpr::Primitive(primitive) => primitive.int(),
            _ => None,
        };
        let receiver = Ident {
            name: som_lang::SELF_VALUE.into(),
            span: name.span.clone(),
        };
        let self_ty = self.self_type_in(None, name.span.clone());
        Some(ValueType { ty, of, returns, int, colon, receiver, self_ty })
    }

    /// Reports a value of an enum that doesn't say their type, one that's missing where it can't
    /// be counted, and a number that doesn't fit the type.
    fn check_variant_values(
        &mut self,
        name: &Ident,
        header: &Span,
        variants: &[Variant],
        values: Option<&ValueType>,
    ) {
        let Some(values) = values else {
            let Some(VariantValue::Given(value)) = variants.iter().find_map(|v| v.value) else {
                return;
            };
            let ty = match &self.ast.exprs[value] {
                Expr::Int(_) => "i32",
                Expr::Float(_) => "f64",
                Expr::Str(_) => "string",
                Expr::Bool(_) => "bool",
                Expr::Char(_) => "char",
                _ => "",
            };
            let span = self.ast.exprs.span(value).clone();
            let shown = if ty.is_empty() { "T" } else { ty };
            let fix = (!ty.is_empty()).then(|| {
                let title = msg!["say its values are ", code(ty)];
                Fix::replace(title, header.after(), format!(": {ty}"))
            });
            self.error(
                span,
                msg![code(&name.name), " doesn't say what type its values are"],
                advice(msg!["write it after its name: ", code(format!("enum {}: {shown}", name.name))]),
                fix,
            );
            return;
        };
        let ty = self.ast.types.span(values.ty).get_text();
        let mut number: i128 = -1;
        for v in variants {
            match (v.value, values.int) {
                (None, None) => self.error_at(
                    v.name.span.clone(),
                    msg![code(&v.name.name), " has no value"],
                    msg![
                        "each variant of an ", code(format!("enum {}: {ty}", name.name)),
                        " has one: ", code(format!("{} = …", v.name.name))
                    ],
                ),
                (value, Some(int)) => {
                    number = match value {
                        Some(VariantValue::Number(n)) => n,
                        _ => number + 1,
                    };
                    if number < int.min() || number > 0 && number as u128 > int.max() {
                        self.error_at(
                            v.name.span.clone(),
                            msg![code(&v.name.name), " is ", code(number.to_string()), ", which doesn't fit in ", code(&*ty)],
                            msg![code(&*ty), " goes from ", code(int.min().to_string()), " to ", code(int.max().to_string())],
                        );
                        return;
                    }
                }
                _ => {}
            }
        }
    }

    /// `impl Cast<string> for Header`, giving each variant's value: `as` calls it, and it meets a
    /// `T is Cast<string>`. One whose values are integers is `self as i32`, which the language does.
    fn variant_values_impl(&mut self, id: Id<Struct>, values: ValueType) {
        let at = values.colon.clone();
        let variable = |segments: Vec<Ident>| Path { segments, written: None };
        let this = Expr::Var(variable(vec![values.receiver.clone()]));
        let this = self.ast.exprs.alloc(this, at.clone());
        let body = match values.int {
            Some(_) => Expr::Cast { value: this, ty: values.ty },
            None => {
                let strukt = self.ast.structs[id].clone();
                let mut arms = Vec::new();
                for v in strukt.variants() {
                    // One without was reported.
                    let Some(VariantValue::Given(body)) = v.value else { continue };
                    let fields = match v.kind {
                        VariantKind::Unit => PatternFields::Unit,
                        VariantKind::Named => PatternFields::Named { fields: Vec::new(), rest: true },
                        VariantKind::Tuple => PatternFields::Tuple(
                            (v.fields.iter())
                                .map(|_| self.ast.patterns.alloc(Pattern::Wildcard, at.clone()))
                                .collect(),
                        ),
                    };
                    let path = variable(vec![strukt.name.clone(), v.name.clone()]);
                    let span = v.name.span.clone();
                    let pattern = self.ast.patterns.alloc(Pattern::Variant { path, fields }, span);
                    arms.push(Arm { pattern, body });
                }
                Expr::Match { scrutinee: this, arms }
            }
        };
        let body = self.ast.exprs.alloc(body, at.clone());
        let ident = |name: &str| Ident { name: name.into(), span: at.clone() };
        let cast = som_lang::LangTrait::Cast;
        let mut func = super::signature(None, Visibility::Private, ident(cast.method().expect("`Cast` has a method")));
        func.params = vec![som_ast::Param {
            name: values.receiver,
            ty: Some(values.self_ty),
            out: false,
            mutable: false,
            default: None,
        }];
        func.returns = Some(values.returns);
        func.body = Some(body);
        let method = self.ast.funcs.alloc(func, at.clone());
        let trait_ = variable(vec![ident(som_lang::PRELUDE_MODULE), ident(cast.name())]);
        self.hidden_impl_of(id, Some((trait_, vec![values.of])), vec![method], at);
    }

    /// `Empty`, `Circle(f32)` or `Rect { w: f32, h: f32 }`, and the value `as` gives of it.
    fn parse_variant(&mut self) -> Option<Variant> {
        let doc = self.doc_comment();
        let facts = self.parse_variant_facts()?;
        self.variant_facts.push(facts);
        let name = self.parse_ident("a variant name")?;
        let mut defaults = Vec::new();
        let (kind, fields) = if self.eat(TokenKind::OpenParen) {
            (VariantKind::Tuple, self.parse_tuple_fields()?)
        } else if self.eat(TokenKind::OpenBrace) {
            let (fields, defaulted) = self.parse_variant_fields()?;
            defaults = defaulted;
            (VariantKind::Named, fields)
        } else {
            (VariantKind::Unit, Vec::new())
        };
        self.variant_defaults.push(defaults);
        let value = match self.at(TokenKind::Equals) {
            true => self.parse_variant_value()?,
            false => None,
        };
        Some(Variant {
            doc,
            name,
            kind,
            value,
            fields,
        })
    }

    /// `(f32, f32)`, after its `(`: fields named by their position. Or `(address: u16)`: by
    /// position, with names too, for every field or none.
    fn parse_tuple_fields(&mut self) -> Option<Vec<Field>> {
        let start = self.current_span();
        let fields = self.parse_comma_list(TokenKind::CloseParen, |p| {
            let name = match p.at(TokenKind::Ident) && p.peek_nth(1) == TokenKind::Colon {
                true => {
                    let name = p.parse_ident("a field name")?;
                    p.advance();
                    Some(name)
                }
                false => None,
            };
            Some((name, p.parse_type()?))
        })?;
        self.expect(
            TokenKind::CloseParen,
            "a closing parenthesis after the fields",
        )?;
        let named = fields.iter().filter(|(name, _)| name.is_some()).count();
        let all_named = named == fields.len();
        if named != 0 && !all_named {
            self.error_at(
                self.span_from(&start),
                "either every field has a name or none does",
                advice(msg!["give each one a name, ", code("address: u16"), ", or leave them all out"]),
            );
        }
        let fields = (fields.into_iter().enumerate())
            .map(|(i, (name, ty))| Field {
                doc: None,
                attributes: Vec::new(),
                visibility: Visibility::Public,
                name: name.filter(|_| all_named).unwrap_or_else(|| Ident {
                    name: i.to_string().into(),
                    span: self.ast.types.span(ty).clone(),
                }),
                ty,
                default: None,
            })
            .collect();
        Some(fields)
    }

    /// `{ w: f32, h: f32 }`, after its `{`. They're as visible as the enum. `{ url: string, at: string
    /// = "main" }`: the defaults too, each its field, value, and the type read again, as for a
    /// struct's.
    #[allow(clippy::type_complexity)]
    fn parse_variant_fields(
        &mut self,
    ) -> Option<(Vec<Field>, Vec<(usize, Id<som_ast::Expr>, Id<som_ast::TypeExpr>)>)> {
        let fields = self.parse_comma_list(TokenKind::CloseBrace, |p| {
            let doc = p.doc_comment();
            let name = p.parse_ident("a field name")?;
            p.expect(TokenKind::Colon, "a field type")?;
            let ty_at = p.pos;
            let ty = p.parse_type()?;
            let default = match p.eat(TokenKind::Equals) {
                true => {
                    let value = p.parse_expr()?;
                    let end = p.pos;
                    p.pos = ty_at;
                    let returns = p.parse_type()?;
                    p.pos = end;
                    Some((value, returns))
                }
                false => None,
            };
            let field = Field {
                doc,
                visibility: Visibility::Public,
                name,
                ty,
                attributes: Vec::new(),
                default: None,
            };
            Some((field, default))
        })?;
        self.expect(TokenKind::CloseBrace, "a closing brace after the fields")?;
        let defaults = (fields.iter().enumerate())
            .filter_map(|(i, (_, default))| default.map(|(value, returns)| (i, value, returns)))
            .collect();
        Some((fields.into_iter().map(|(field, _)| field).collect(), defaults))
    }

    /// `= 87`, `= -1` or `= "content-type"`, at the `=`: what a variant converts to, whether it
    /// holds values or not: `Gtao(Gtao) = 1`.
    fn parse_variant_value(&mut self) -> Option<Option<VariantValue>> {
        let at = self.current_span();
        self.advance();
        if !self.variant_values.as_ref().is_some_and(|v| v.int.is_some()) {
            return Some(Some(VariantValue::Given(self.parse_expr()?)));
        }
        let negative = self.eat(TokenKind::Minus);
        let n = self.parse_count("the variant's number")?;
        match i128::try_from(n) {
            Ok(n) if negative => Some(Some(VariantValue::Number(-n))),
            Ok(n) => Some(Some(VariantValue::Number(n))),
            Err(_) => {
                self.error_at(at, "this number doesn't fit in `i128`", "");
                Some(None)
            }
        }
    }
}

/// What an `enum { … }` in the type of the field being read is: see [`Parser::parse_inline_enum`].
pub(crate) struct InlineEnum {
    /// `Url::Scheme`, one name with the `::` in it, where the field's name is.
    name: Ident,
    /// The field's.
    visibility: Visibility,
    doc: Option<String>,
    /// The struct's: the enum has those it names.
    generics: Vec<som_ast::Generic>,
    /// The struct's `@Copy`, `@Eq` and `@Hash`, which it couldn't have if the enum didn't.
    attributes: Vec<som_ast::Attribute>,
    /// The tokens each one read is from and to: a type with a default after it is read twice.
    read: Vec<(usize, usize)>,
}

impl InlineEnum {
    fn of_field(
        owner: &str,
        generics: &[som_ast::Generic],
        attributes: &[som_ast::Attribute],
        field: &Ident,
        visibility: Visibility,
        doc: &Option<String>,
    ) -> InlineEnum {
        InlineEnum {
            name: Ident {
                name: som_ast::nested_name(owner, &type_name(&field.name)).into(),
                span: field.span.clone(),
            },
            visibility,
            doc: doc.clone(),
            generics: generics.to_vec(),
            attributes: (attributes.iter())
                .filter(|a| matches!(&*a.name.name, "Copy" | "Eq" | "Hash"))
                .cloned()
                .collect(),
            read: Vec::new(),
        }
    }
}

/// `BlendMode` for a field `blend_mode`.
fn type_name(field: &str) -> String {
    (field.split('_'))
        .flat_map(|word| {
            let mut chars = word.chars();
            chars.next().map(|c| c.to_uppercase().chain(chars).collect::<String>())
        })
        .collect()
}

/// `i32` in `enum Key: i32`, as it's read for each place it goes in.
pub(crate) struct ValueType {
    /// The enum's own.
    ty: Id<TypeExpr>,
    /// The `T` of its `Cast<T>`, and what `cast` returns.
    of: Id<TypeExpr>,
    returns: Id<TypeExpr>,
    /// Which integer it is, if it is one: the values are numbers, counted on where left out.
    int: Option<som_lang::IntTy>,
    colon: Span,
    /// `self` and its type, of `cast`.
    receiver: Ident,
    self_ty: Id<TypeExpr>,
}
