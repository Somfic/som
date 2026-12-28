//! Items: what a file declares, and the loose statements of an implicit `fn main()`.

mod attribute;
mod attrs;
mod externs;
mod func;
mod impl_trait;
pub(crate) mod struct_enum;
mod when;

pub(crate) use func::ParamDefault;
use std::sync::Arc;

use som_ast::{Alias, Const, Expr, Func, Id, Ident, Item, TypeExpr, Use, Visibility};
use som_base::message::code;
use som_base::{Fix, Span, foreign, msg};
use som_lang::Builtin;
use som_lexer::TokenKind;

use crate::grammar::{ITEM_KEYWORDS, VISIBILITY};
use crate::report::RecoveryLevel;
use crate::{Parser, StmtOrExpr};

impl Parser<'_> {
    pub(crate) fn at_item(&self) -> bool {
        // `pub fn …`: who can see it, then the item. Other languages' `public` and
        // `static` too, reported when the item's read.
        let mut at = 0;
        while VISIBILITY.contains(&self.peek_nth(at)) || self.foreign_modifier(at).is_some() {
            at += 1;
        }
        self.at_where()
            || ITEM_KEYWORDS.contains(&self.peek_nth(at))
            || self.at_const(at)
            || self.at_check(at)
            || self.foreign_fn(at)
            || self.c_style_fn(at)
            || self.foreign_struct(at)
    }

    /// A file is a list of items, optionally followed by loose statements that form the body
    /// of an implicit `fn main()`.
    pub(crate) fn parse_program(&mut self) {
        let draft = self.at_draft_file();
        if draft {
            self.advance();
            self.advance();
            self.eat(TokenKind::Semicolon);
            self.skip_trivia();
        }
        self.parse_items_and_main();
        if draft {
            let file = self.current_span().source.clone();
            let own: Vec<_> = (self.ast.funcs.iter())
                .map(|(id, _)| id)
                .filter(|&id| Arc::ptr_eq(&self.ast.funcs.span(id).source, &file))
                .collect();
            for id in own {
                self.ast.funcs.get_mut(id).draft = true;
            }
        }
    }

    /// `@draft file`, first in one: said of every function in it.
    fn at_draft_file(&self) -> bool {
        self.at_builtin(Builtin::Draft)
            && self.ident_ahead(1) == Some("file")
    }

    fn parse_items_and_main(&mut self) {
        while !self.at_eof() {
            if self.at_attribute_for() {
                self.parse_attribute_for();
            } else if self.at_item_for(false) {
                self.expand_for();
            } else if self.at_item_if() {
                self.parse_item_if();
            } else if self.at_item() {
                self.parse_item();
            } else {
                break;
            }
        }
        if !self.at_eof() {
            self.parse_implicit_main();
        }
        // `/// …` with nothing after it in the file.
        self.note_stray_doc();
    }

    fn parse_item(&mut self) {
        self.ctx.impl_block = false;
        if self.at_where() {
            self.parse_wheres();
            return;
        }
        let at = self.current_span();
        self.visibility = self.parse_visibility();
        self.check_container_visibility(at);
        if self.at(TokenKind::Fn)
            && let Some(at) = self.yields_ahead()
        {
            let errors = self.errors.len();
            if !self.expand_coroutine(&at) && self.errors.len() > errors {
                self.wheres = Default::default();
                self.visibility = Visibility::Private;
                self.skip_function();
                return;
            }
        }
        let item = match self.peek() {
            TokenKind::Fn => self.parse_function().map(Item::Func),
            TokenKind::Ident if self.foreign_fn(0) => self.parse_function().map(Item::Func),
            _ if self.c_style_fn(0) => self.parse_function().map(Item::Func),
            TokenKind::Ident if self.foreign_struct(0) => self.parse_struct().map(Item::Struct),
            TokenKind::Extern if self.peek_nth(1) == TokenKind::Struct => {
                self.parse_struct().map(Item::Struct)
            }
            TokenKind::Extern => self.parse_extern().map(Item::Extern),
            TokenKind::Struct => self.parse_struct().map(Item::Struct),
            TokenKind::Enum => self.parse_enum().map(Item::Struct),
            TokenKind::Trait => self.parse_trait().map(Item::Trait),
            TokenKind::Use if self.peek_nth(1) == TokenKind::Extern => {
                self.parse_use_extern().map(Item::Extern)
            }
            TokenKind::Use => self.parse_use().map(Item::Use),
            TokenKind::Impl => self.parse_impl().map(Item::Impl),
            TokenKind::Type => self.parse_alias().map(Item::Alias),
            TokenKind::Builtin | TokenKind::Ident if self.at_const(0) => {
                self.parse_const().map(Item::Const)
            }
            TokenKind::Builtin if self.at_check(0) => self.parse_check().map(Item::Const),
            _ => unreachable!("caller checks at_item"),
        };
        for value in std::mem::take(&mut self.attribute_values) {
            self.add_item(Item::Func(value));
        }
        match item {
            Some(item) => {
                self.add_item(item);
                for default in std::mem::take(&mut self.default_funcs) {
                    self.add_item(Item::Func(default));
                }
            }
            None => self.recover(RecoveryLevel::Declaration),
        }
    }

    /// Who can see an `impl` block or an `extern` block is said on what's in it. A `use` can
    /// be `pub`, passing on what it brings; not `mod` or `lib`.
    fn check_container_visibility(&mut self, at: som_ast::Span) {
        if self.visibility == Visibility::Private
            || self.visibility == Visibility::Public && self.peek() == TokenKind::Use
            || !matches!(
                self.peek(),
                TokenKind::Use | TokenKind::Impl | TokenKind::Extern
            )
            || self.peek_nth(1) == TokenKind::Struct
        {
            return;
        }
        self.error_at(
            at,
            msg![
                "a ",
                code(self.peek().to_string()),
                " can't be ",
                code("pub"),
                ", ",
                code("pkg"),
                " or ",
                code("mod")
            ],
            "who can see something is said on each item inside it",
        );
        self.visibility = Visibility::Private;
    }

    fn parse_implicit_main(&mut self) {
        let start = self.current_span();
        let mut stmts = Vec::new();
        let mut value = None;
        while !self.at_eof() {
            // Items may be interleaved with the statements.
            if self.at_attribute_for() {
                self.parse_attribute_for();
                continue;
            }
            if self.at_item_for(false) {
                self.expand_for();
                continue;
            }
            if self.at_item_if() {
                self.parse_item_if();
                continue;
            }
            if self.at_item() {
                self.parse_item();
                continue;
            }
            let before = self.pos;
            // A script's first `///` says what the script is.
            if !stmts.is_empty() {
                self.note_stray_doc_above_stmt();
            }
            match self.parse_stmt_or_expr() {
                StmtOrExpr::Stmt(stmt) => {
                    stmts.push(stmt);
                    stmts.append(&mut self.following);
                }
                StmtOrExpr::Expr(expr) if self.at_eof() => value = Some(expr),
                StmtOrExpr::Expr(expr) => {
                    self.error_missing("expected ;", "a semicolon after the expression");
                    if !self.keep_unterminated(expr, before, &mut stmts) {
                        break;
                    }
                }
                StmtOrExpr::Error => self.recover(RecoveryLevel::Statement),
            }
        }
        let span = self.span_from(&start);
        if self.package && value.is_none() {
            self.no_package(start.clone());
        }
        let body = self
            .ast
            .exprs
            .alloc(Expr::Block { stmts, value }, span.clone());
        let entry = match self.package {
            true => som_lang::PACKAGE_FN,
            false => som_lang::ENTRY_POINT,
        };
        let name = Ident {
            name: entry.into(),
            span: start.clone(),
        };
        // `@package.som`'s gives its `Package`.
        let returns = (self.package).then(|| {
            let package = som_lang::PACKAGE_MODULE.into_iter().chain(["Package"]);
            // Of no length: the code doesn't say it, so no error points to it.
            self.synthetic_type(package, &start.before())
        });
        let func = Func {
            body: Some(body),
            returns,
            ..signature(None, Visibility::Private, name)
        };
        let id = self.ast.funcs.alloc(func, span);
        self.add_item(Item::Func(id));
    }

    /// After `@package.som`'s items: `use som::package`, and `@package text`, which gives
    /// `@package().written`. A file with no loose statements gives no
    /// `Package`: it's told it has to end in one.
    pub(crate) fn package_items(&mut self, start: Span) {
        let has_package = (self.ast.modules[self.module].items.iter()).any(|item| {
            matches!(item, Item::Func(f) if &*self.ast.funcs[*f].name.name == som_lang::PACKAGE_FN)
        });
        if !has_package {
            self.no_package(start);
            return;
        }
        let path = |names: &[&str]| som_ast::Path {
            segments: (names.iter())
                .map(|n| Ident {
                    name: (*n).into(),
                    span: start.clone(),
                })
                .collect(),
            written: None,
        };
        self.add_item(Item::Use(som_ast::Use {
            path: path(&som_lang::PACKAGE_MODULE),
            alias: None,
            all: Some(start.clone()),
            public: false,
        }));
        let call = Expr::Call {
            callee: path(&[som_lang::PACKAGE_FN]),
            owner_args: Vec::new(),
            type_args: Vec::new(),
            args: Vec::new(),
        };
        let package = self.ast.exprs.alloc(call, start.clone());
        let written = Expr::Field {
            object: package,
            field: Ident {
                name: "written".into(),
                span: start.clone(),
            },
        };
        let text = self.ast.exprs.alloc(written, start.clone());
        let returns = self.synthetic_type(["string"].into_iter(), &start);
        let name = Ident {
            name: som_lang::PACKAGE_TEXT_FN.into(),
            span: start.clone(),
        };
        let func = Func {
            body: Some(text),
            returns: Some(returns),
            ..signature(None, Visibility::Private, name)
        };
        let id = self.ast.funcs.alloc(func, start);
        self.add_item(Item::Func(id));
    }

    /// `@package.som` doesn't end in a value, so gives no `Package`: empty, only items, or
    /// statements alone. Fixed by ending it in one named after its folder.
    fn no_package(&mut self, start: Span) {
        let source = start.source.clone();
        let content = source.content();
        let name = (source.path())
            .and_then(|p| p.parent()?.file_name())
            .map_or("name".into(), |n| n.to_string_lossy().into_owned());
        let end = Span::from_range(content.len()..content.len(), source.clone());
        let gap = match content.trim_end().is_empty() {
            true => "",
            false if content.ends_with('\n') => "\n",
            false => "\n\n",
        };
        let fix = Fix::replace(
            msg!["end it in a ", code("Package")],
            end,
            format!("{gap}Package {{ name: \"{name}\" }}\n"),
        );
        // At what it ends in, if anything.
        let at = match content.trim().is_empty() {
            true => start,
            false => self.previous_span(),
        };
        self.error(
            at,
            msg![code(som_lang::PACKAGE_FILE), " doesn't end in a ", code("Package")],
            msg!["it ends here, without a value"],
            Some(fix),
        );
    }

    /// The type `names` names, as if written at `at`: `som::package::Package`.
    fn synthetic_type<'n>(&mut self, names: impl Iterator<Item = &'n str>, at: &Span) -> Id<TypeExpr> {
        let path = som_ast::Path {
            segments: names
                .map(|n| Ident {
                    name: n.into(),
                    span: at.clone(),
                })
                .collect(),
            written: None,
        };
        let ty = TypeExpr::Named {
            path,
            args: Vec::new(),
        };
        self.ast.types.alloc(ty, at.clone())
    }

    /// `type Vector3 = Vector<3, f32>;`, or `type Vector3<T> = Vector<3, T>;`.
    fn parse_alias(&mut self) -> Option<Alias> {
        let doc = self.doc_comment();
        self.expect(TokenKind::Type, "a type alias")?;
        let name = self.parse_ident("a type alias name")?;
        // `type Color<N: usize = 3> = distinct …`: a distinct type's can have defaults.
        let generics = self.parse_generics(true)?;
        self.expect(TokenKind::Equals, "`=` and the type")?;
        let distinct = self.eat(TokenKind::Distinct);
        let ty = self.parse_type()?;
        self.expect_terminator("a semicolon after the type alias")?;
        Some(Alias {
            doc,
            visibility: std::mem::take(&mut self.visibility),
            name,
            generics,
            ty,
            distinct,
        })
    }

    /// At `@const NAME:` or `@const NAME =`, `at` tokens ahead. Another language's
    /// `const NAME =` too, reported when it's read.
    pub(crate) fn at_const(&self, at: usize) -> bool {
        let written = self.builtin_ahead(at) == Some(Builtin::Const);
        (written || self.foreign_keyword(at, &foreign::CONST).is_some())
            && self.peek_nth(at + 1) == TokenKind::Ident
            && matches!(self.peek_nth(at + 2), TokenKind::Colon | TokenKind::Equals)
    }

    /// At a call made while compiling, on its own, `at` tokens ahead: `@assert(…);`. Or at
    /// `@const` without a name after it, which is reported.
    fn at_check(&self, at: usize) -> bool {
        let unnamed = self.builtin_ahead(at) == Some(Builtin::Const) && !self.at_const(at);
        unnamed || self.at_comptime_call(at)
    }

    /// `@assert(SIZE % 8 == 0, "…");`: code run while compiling for what it checks.
    fn parse_check(&mut self) -> Option<Id<Const>> {
        let start = self.current_span();
        if !self.at_comptime_call(0) {
            self.error_at(
                start.clone(),
                msg!["a constant needs a name: ", code("@const NAME = …;")],
                msg![
                    "to run a check while compiling, call it with ",
                    code("@"),
                    ": ",
                    code("@assert(…);")
                ],
            );
            self.advance();
        }
        let value = self.parse_expr()?;
        self.expect_terminator("a semicolon after it")?;
        let span = self.span_from(&start);
        let name = Ident {
            name: Const::UNNAMED.into(),
            span: start,
        };
        let c = Const {
            doc: None,
            visibility: Visibility::Private,
            name,
            ty: None,
            value,
            in_place: false,
        };
        Some(self.ast.consts.alloc(c, span))
    }

    /// `@const W: i32 = 60;`
    pub(crate) fn parse_const(&mut self) -> Option<Id<Const>> {
        let doc = self.doc_comment();
        let start = self.current_span();
        // `const MAX = 10;`: another language's, reported and read as `@const`.
        if let Some(found) = self.foreign_keyword(0, &foreign::CONST) {
            let message = msg![
                "som declares constants with ",
                code(found.som),
                ", not ",
                code(found.written)
            ];
            let fix = Fix::change_to(start.clone(), found.som);
            self.report_foreign(start.clone(), message, found, Some(fix));
        }
        self.advance();
        let name = self.parse_ident("a constant name")?;
        let ty = match self.at(TokenKind::Colon) {
            true => {
                self.advance();
                Some(self.parse_type()?)
            }
            false => None,
        };
        self.expect(TokenKind::Equals, "`=` and the constant's value")?;
        let value = self.parse_expr()?;
        self.expect_terminator("a semicolon after the constant")?;
        let span = self.span_from(&start);
        let c = Const {
            doc,
            visibility: std::mem::take(&mut self.visibility),
            name,
            ty,
            value,
            in_place: false,
        };
        Some(self.ast.consts.alloc(c, span))
    }

    pub(crate) fn parse_use(&mut self) -> Option<Use> {
        let public = std::mem::take(&mut self.visibility) == Visibility::Public;
        self.expect(TokenKind::Use, "a use statement")?;
        let start = self.current_span();
        let mut path = self.parse_path("an import path")?;
        // `use std.io`: other languages' paths, reported and read as the `std::io` meant.
        if self.at(TokenKind::Dot) && self.peek_nth(1) == TokenKind::Ident {
            while self.at(TokenKind::Dot) && self.peek_nth(1) == TokenKind::Ident {
                self.advance();
                path.segments.push(self.parse_ident("a module name")?);
            }
            let span = self.span_from(&start);
            let written: Vec<&str> = path.segments.iter().map(|s| &*s.name).collect();
            let fixed = written.join("::");
            self.error(
                span.clone(),
                msg![
                    "som separates a path with ",
                    code("::"),
                    ", not ",
                    code(".")
                ],
                msg!["write it ", code(&fixed)],
                Some(Fix::change_to(span, fixed)),
            );
        }
        let all = self.parse_use_all();
        // `use wgpu as gpu3d`: called by another name here.
        let alias = match self.at(TokenKind::As) {
            true => {
                self.advance();
                Some(self.parse_ident("the name to call it by")?)
            }
            false => None,
        };
        self.expect_terminator("a semicolon after the use statement")?;
        Some(Use {
            path,
            public,
            alias,
            all,
        })
    }
}

/// A function named `name` with nothing else said of it yet.
fn signature(doc: Option<String>, visibility: Visibility, name: Ident) -> Func {
    Func {
        doc,
        visibility,
        name,
        generics: Vec::new(),
        wheres: Vec::new(),
        params: Vec::new(),
        from_params: Vec::new(),
        returns: None,
        never_returns: false,
        body: None,
        variadic: false,
        link_name: None,
        c_type: None,
        weak: false,
        library: None,
        in_trait: false,
        on_values: false,
        prop: false,
        writable: false,
        requires: Vec::new(),
        ensures: Vec::new(),
        calls: Vec::new(),
        effects: Vec::new(),
        test: false,
        draft: false,
        when: Vec::new(),
    }
}
