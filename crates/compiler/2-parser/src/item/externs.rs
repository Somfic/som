use som_base::advice;
use som_ast::{Extern, Func, Id, Span};
use som_base::message::code;
use som_base::msg;
use som_lang::Builtin;
use som_lexer::TokenKind;

use super::signature;
use crate::Parser;
use crate::cursor::unquoted;
use crate::report::RecoveryLevel;

/// `extern "raylib" from "raylib.h"`: only a keyword there, so it can still name things
/// elsewhere.
const FROM: &str = "from";
const HEADER_EXTENSION: &str = ".h";

impl Parser<'_> {
    /// `use extern "raylib" …`: an extern block whose library module is also `use`d.
    pub(super) fn parse_use_extern(&mut self) -> Option<Extern> {
        let public = std::mem::take(&mut self.visibility) == som_ast::Visibility::Public;
        self.expect(TokenKind::Use, "a use statement")?;
        let mut block = self.parse_extern()?;
        if block.library.is_none() {
            let span = self.previous_span();
            self.error_at(
                span,
                msg!["only a library's declarations can be ", code("use"), "d"],
                advice(msg!["name the library: ", code("use extern \"lib\" { … }")]),
            );
        }
        block.use_module = true;
        block.public = public;
        Some(block)
    }

    /// `extern "lib" { fn foo(); }`, or `extern "lib" from "lib.h";`.
    pub(super) fn parse_extern(&mut self) -> Option<Extern> {
        let start = self.current_span();
        self.expect(TokenKind::Extern, "an extern block")?;
        let library = self.at(TokenKind::Text).then(|| self.parse_quoted());
        let all = library.as_ref().and_then(|_| self.parse_use_all());
        // `use extern "stb_image" as image2d`: its module called by another name.
        let alias = match library.is_some() && self.at(TokenKind::As) {
            true => {
                self.advance();
                Some(self.parse_ident("the name to call the library by")?)
            }
            false => None,
        };
        let header = match self.ident_ahead(0) == Some(FROM) {
            true => Some(self.parse_header()?),
            false => None,
        };
        // `extern "raylib";` is short for `extern "raylib" from "raylib.h";`.
        if (header.is_some() || library.is_some()) && self.eat_terminator() {
            let header = header.or_else(|| {
                let (name, span) = library.clone().expect("a library or a header");
                Some((format!("{name}{HEADER_EXTENSION}"), span))
            });
            let mut block = self.extern_block(start, library, header, Vec::new());
            block.alias = alias;
            block.all = all;
            return Some(block);
        }
        self.expect(
            TokenKind::OpenBrace,
            "a list of extern function declarations",
        )?;
        let mut funcs = Vec::new();
        while !self.at(TokenKind::CloseBrace) && !self.at_eof() {
            let doc = self.doc_comment();
            let c_type = match self.at_builtin(Builtin::CType) {
                true => match self.parse_c_type() {
                    Some(c_type) => Some(c_type),
                    None => {
                        self.recover(RecoveryLevel::Declaration);
                        continue;
                    }
                },
                false => None,
            };
            let weak = self.at_builtin(Builtin::Weak);
            if weak {
                self.advance();
            }
            self.visibility = self.parse_visibility();
            if !self.at_fn() {
                self.error_missing(
                    "missing an extern function declaration",
                    "an extern function declaration",
                );
                self.recover(RecoveryLevel::Declaration);
                continue;
            }
            match self.parse_extern_func(doc, c_type, weak) {
                Some(id) => funcs.push(id),
                None => self.recover(RecoveryLevel::Declaration),
            }
        }
        self.expect(TokenKind::CloseBrace, "a closing brace after extern block")?;
        if library
            .as_ref()
            .is_some_and(|(l, _)| l == som_lang::GPU_BUILTINS_LIBRARY)
        {
            self.ast.gpu_builtins.extend(funcs.iter().copied());
        }
        if library
            .as_ref()
            .is_some_and(|(l, _)| som_lang::is_js_module(l))
        {
            self.ast.js_funcs.extend(funcs.iter().copied());
        }
        let mut block = self.extern_block(start, library, header, funcs);
        block.alias = alias;
        block.all = all;
        Some(block)
    }

    fn extern_block(
        &self,
        start: Span,
        library: Option<(String, Span)>,
        header: Option<(String, Span)>,
        funcs: Vec<Id<Func>>,
    ) -> Extern {
        let (library, library_span) = library.unzip();
        Extern {
            span: self.span_from(&start),
            library,
            library_span,
            header,
            use_module: false,
            public: false,
            alias: None,
            all: None,
            module: None,
            funcs,
        }
    }

    /// A text literal's text, and where it is.
    pub(super) fn parse_quoted(&mut self) -> (String, Span) {
        let token = self.peek_token();
        let quoted = (unquoted(&token.text).to_string(), token.span.clone());
        self.advance();
        quoted
    }

    /// `from "raylib.h"`, at `from`: a C header to import the declarations from.
    fn parse_header(&mut self) -> Option<(String, Span)> {
        self.advance();
        if !self.at(TokenKind::Text) {
            self.error_expected(&[TokenKind::Text], "a header file name");
            return None;
        }
        Some(self.parse_quoted())
    }

    /// `@c_type("int (const char *, ...)")`: the type C declares the function below with.
    fn parse_c_type(&mut self) -> Option<Box<str>> {
        let start = self.current_span();
        self.advance();
        self.expect(TokenKind::OpenParen, "`(` and the function's C type")?;
        if !self.at(TokenKind::Text) {
            self.error_expected(&[TokenKind::Text], "the function's C type, in quotes");
            return None;
        }
        let (text, span) = self.parse_quoted();
        self.expect(TokenKind::CloseParen, "`)` after the C type")?;
        if som_lang::c_function_type(&text).is_none() {
            self.error_at(
                span,
                msg!["not a C function type: ", code(&text)],
                advice(msg![
                    "write what it returns, then its parameters' types, like ",
                    code("int (const char *, ...)")
                ]),
            );
            return None;
        }
        if !self.at_fn() && !matches!(self.peek(), TokenKind::Pub) && !self.at_builtin(Builtin::Weak) {
            self.error_at(
                self.span_from(&start),
                msg![code("@c_type"), " is for an extern function"],
                advice(msg!["put it on the line above its ", code("fn")]),
            );
            return None;
        }
        Some(text.into())
    }

    /// `fn name(params) -> Ret;`, with what's said above it.
    fn parse_extern_func(
        &mut self,
        doc: Option<String>,
        c_type: Option<Box<str>>,
        weak: bool,
    ) -> Option<Id<Func>> {
        let doc = doc.or_else(|| self.doc_comment());
        let visibility = std::mem::take(&mut self.visibility);
        let start = self.current_span();
        self.expect_fn("a function declaration")?;
        let name = self.parse_ident("a function name")?;
        // WGSL's built-ins take any of a kind, `textureSample` any texture: `<F>` says so.
        let generics = self.parse_generics(false)?;
        let (params, variadic) = self.parse_params(true)?;
        let never_returns = self.eat_never_returns();
        let returns = if self.void_return() {
            None
        } else if self.eat(TokenKind::Arrow) {
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect_terminator("a semicolon after extern function declaration")?;
        let span = self.span_from(&start);
        let func = Func {
            params,
            returns,
            never_returns,
            variadic,
            c_type,
            weak,
            generics,
            ..signature(doc, visibility, name)
        };
        Some(self.ast.funcs.alloc(func, span))
    }
}
