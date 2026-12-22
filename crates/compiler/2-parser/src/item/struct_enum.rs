use som_ast::{Field, Id, Ident, Struct, Variant, VariantKind, Visibility};
use som_base::message::code;
use som_base::{Fix, Span, msg};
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
            false => self.parse_struct_fields(&name.name)?,
        };
        let span = self.span_from(&start);
        let s = Struct {
            doc,
            visibility,
            name,
            generics,
            fields,
            variants: None,
            // A handle is just a pointer, so copying it copies nothing C owns.
            copy: handle,
            handle,
            attributes: wheres.attributes,
            annotations: wheres.annotations,
        };
        let close = span.clone();
        let id = self.ast.structs.alloc(s, span);
        let mut methods = self.always_methods(id, wheres.always);
        methods.extend(self.default_methods(id, defaults));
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
        let name = self.ast.structs[id].name.clone();
        let generics = self.ast.structs[id].generics.clone();
        let target_args = (generics.iter())
            .map(|g| {
                let path = som_ast::Path {
                    segments: vec![g.name.clone()],
                    variant: None,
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
                variant: None,
            },
            target_args,
            target_ty: None,
            trait_: None,
            types: Vec::new(),
            generics,
            methods,
            consts: Vec::new(),
            uses: Vec::new(),
            close,
            attribute: None,
            optional: false,
        }));
    }

    /// `{ x: i32, y: i32 }`. Methods written among the fields, as in another language's
    /// class, are skipped and reported, to move to an `impl` block.
    fn parse_struct_fields(&mut self, name: &str) -> Option<(Vec<Field>, Vec<FieldDefault>)> {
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
            let (field, separated, default) = self.parse_field()?;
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
    ) -> Option<(Field, bool, Option<(Id<som_ast::Expr>, Id<som_ast::TypeExpr>)>)> {
        let doc = self.doc_comment();
        let mut annotations = Vec::new();
        while self.at_derive() {
            annotations.push(self.parse_annotation()?);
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
            let ty = self.parse_type()?;
            let default = match self.eat(TokenKind::Equals) {
                true => {
                    let value = self.parse_expr()?;
                    // The function's own copy of the type: its generics are the impl's.
                    let end = self.pos;
                    self.pos = ty_at;
                    let returns = self.parse_type()?;
                    self.pos = end;
                    Some((value, returns))
                }
                false => None,
            };
            let field = Field {
                doc,
                visibility,
                name,
                ty,
                annotations,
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
            msg!["write it ", code(&fixed)],
            Some(Fix::change_to(span, fixed)),
        );
        let field = Field {
            doc,
            visibility,
            name,
            ty,
            annotations,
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

    /// `enum Shape { Circle(f32), Rect { w: f32, h: f32 }, Empty }`.
    pub(super) fn parse_enum(&mut self) -> Option<Id<Struct>> {
        let wheres = std::mem::take(&mut self.wheres);
        let doc = wheres.doc.or_else(|| self.doc_comment());
        let visibility = std::mem::take(&mut self.visibility);
        let start = self.current_span();
        self.expect(TokenKind::Enum, "an enum declaration")?;
        let name = self.parse_ident("an enum name")?;
        let generics = self.parse_generics(true)?;
        self.expect(TokenKind::OpenBrace, "a list of enum variants")?;
        self.expand_fors_within();
        let outer_facts = std::mem::take(&mut self.variant_facts);
        let outer_defaults = std::mem::take(&mut self.variant_defaults);
        let variants = self.parse_comma_list(TokenKind::CloseBrace, |p| p.parse_variant());
        let facts = std::mem::replace(&mut self.variant_facts, outer_facts);
        let defaults = std::mem::replace(&mut self.variant_defaults, outer_defaults);
        let variants = variants?;
        self.expect(TokenKind::CloseBrace, "a closing brace after the variants")?;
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
            copy,
            handle: false,
            attributes: wheres.attributes,
            annotations: wheres.annotations,
        };
        let close = span.clone();
        let id = self.ast.structs.alloc(s, span);
        if facts.iter().any(|f| !f.is_empty()) {
            self.variant_facts_impl(id, facts, close.clone());
        }
        if defaults.iter().any(|d| !d.is_empty()) {
            self.variant_default_methods(id, defaults, close);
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
                variant: None,
            },
            target_args: Vec::new(),
            target_ty: None,
            trait_: None,
            types: Vec::new(),
            generics,
            methods,
            consts: Vec::new(),
            uses: Vec::new(),
            close,
            attribute: None,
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

    /// `Empty`, `Circle(f32)` or `Rect { w: f32, h: f32 }`, and the number it converts to.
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
                msg!["give each one a name, ", code("address: u16"), ", or leave them all out"],
            );
        }
        let fields = (fields.into_iter().enumerate())
            .map(|(i, (name, ty))| Field {
                doc: None,
                annotations: Vec::new(),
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
                annotations: Vec::new(),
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

    /// `= 87`, `= -1`, at the `=`: the number a variant converts to, whether it holds values or not:
    /// `Gtao(Gtao) = 1`.
    fn parse_variant_value(&mut self) -> Option<Option<i128>> {
        let at = self.current_span();
        self.advance();
        let negative = self.eat(TokenKind::Minus);
        let n = self.parse_count("the variant's number")?;
        match i128::try_from(n) {
            Ok(n) if negative => Some(Some(-n)),
            Ok(n) => Some(Some(n)),
            Err(_) => {
                self.error_at(at, "number is too large", "this does not fit in an `i128`");
                Some(None)
            }
        }
    }
}
