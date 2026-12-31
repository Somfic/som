//! `fn loads(path: string, gpu: &mut Gpu) -> Level yields Loading { … }`, a function that
//! stops at each `yield` and goes on when it's polled again. It's written out, on tokens, as what
//! it stands for:
//!
//! - `loads(path)`, which only gives a `loads::Coroutine` of what it's given;
//! - that struct, with `now`, the last thing it yielded, and its `poll` and `finish`, which are
//!   given its references each time: `gpu`. Dropped half way, it drops what it holds;
//! - `loads::run`, a function with the body, a `yield` in it a call of `som::coroutine::suspend`.
//!
//! What it holds from one `yield` to the next is only known once it's lowered, so the struct gets
//! those fields then (`som_borrowcheck::split_coroutines`).

use std::sync::Arc;

use som_ast::{Expr, Id, Ident, Path, Span, Stmt};
use som_base::message::code;
use som_base::{Source, advice, msg};
use som_lexer::{Token, TokenKind, lex};

use crate::Parser;

/// Before a name in the text written out here, for one no code can write.
const HIDDEN: &str = "__";

/// What a `yield` in the body being read has to know of the function it's in.
#[derive(Clone)]
pub(crate) struct Coroutine {
    /// The parameters it's given each time it's polled.
    lent: Vec<Ident>,
    /// It gives something once it's done.
    returns: bool,
    yields: bool,
}

/// A parameter, as the tokens it's written with.
struct Given {
    name: Token,
    mutable: bool,
    ty: Vec<Token>,
    default: Vec<Token>,
}

impl Given {
    /// `gpu: &mut Gpu`: given each time it's polled, and not kept.
    fn is_lent(&self) -> bool {
        self.ty
            .first()
            .is_some_and(|t| t.kind == TokenKind::Ampersand)
    }
}

/// A function's parts, as the tokens they're written with, without spaces and comments but in its body.
struct Parts {
    name: Token,
    generics: Vec<Token>,
    params: Vec<Given>,
    returns: Vec<Token>,
    yields: Vec<Token>,
    /// What's between its braces.
    body: Vec<Token>,
}

impl Parser<'_> {
    /// At the `fn` of a function that `yields`, which is at `at`: puts what it stands for in its place. Whether it did:
    /// one that can't be is reported.
    pub(crate) fn expand_coroutine(&mut self, at: &Span) -> bool {
        self.check_said_above(at);
        let start = self.pos;
        let Some((parts, past)) = self.coroutine_parts() else {
            return false;
        };
        let written = self.write_coroutine(parts);
        self.tokens.splice(start..past, written);
        self.pos = start;
        true
    }

    /// At the `yields` of a method, which it goes past.
    pub(crate) fn error_not_a_method(&mut self) {
        self.error_at(
            self.current_span(),
            msg!["a method can't yield yet"],
            advice(msg![
                "make it a function outside the ",
                code("impl"),
                ", given what it's called on"
            ]),
        );
        self.advance();
        if !self.at(TokenKind::OpenBrace) {
            let _ = self.parse_type();
        }
    }

    /// At a `fn`: where its signature's `yields` is, if it has one.
    pub(crate) fn yields_ahead(&self) -> Option<Span> {
        let mut depth = 0usize;
        let mut before = TokenKind::Fn;
        for token in self.tokens[self.pos + 1..]
            .iter()
            .filter(|t| !t.kind.is_trivia())
        {
            match token.kind {
                TokenKind::OpenParen | TokenKind::OpenBracket => depth += 1,
                TokenKind::CloseParen | TokenKind::CloseBracket => depth = depth.saturating_sub(1),
                TokenKind::OpenBrace | TokenKind::Equals | TokenKind::Semicolon | TokenKind::Fn
                    if depth == 0 =>
                {
                    return None;
                }
                // Not the function's own name, or a type's of that name.
                TokenKind::Ident
                    if depth == 0
                        && *token.text == *som_lang::YIELDS_KEYWORD
                        && !matches!(before, TokenKind::Fn | TokenKind::Arrow) =>
                {
                    return Some(token.span.clone());
                }
                _ => {}
            }
            before = token.kind;
        }
        None
    }

    /// Reports what's said above a function that `yields`, which would go to neither what's called nor its body.
    fn check_said_above(&mut self, at: &Span) {
        let said = std::mem::take(&mut self.wheres);
        if !(said.only_declares_attribute() && said.attribute_on.is_none()) {
            self.error_at(
                at.clone(),
                msg![
                    "a function that ",
                    code(som_lang::YIELDS_KEYWORD),
                    " can't have anything said above it"
                ],
                advice("say it of a function of its own, and call that in this one"),
            );
        }
        self.wheres.doc = said.doc;
        self.wheres.start = said.start;
    }

    fn coroutine_parts(&mut self) -> Option<(Parts, usize)> {
        // Each token that says something, by its index.
        let solid: Vec<usize> = (self.pos..self.tokens.len())
            .filter(|&i| !self.tokens[i].kind.is_trivia())
            .collect();
        let kind = |n: usize| {
            solid
                .get(n)
                .map_or(TokenKind::Eof, |&i| self.tokens[i].kind)
        };
        let token = |n: usize| self.tokens[solid[n]].clone();
        let is_word = |n: usize, word: &str| {
            kind(n) == TokenKind::Ident && *self.tokens[solid[n]].text == *word
        };
        let wrong = |span: Span, title, hint| Err::<(), _>((span, title, hint));

        let mut n = 1;
        if kind(n) != TokenKind::Ident {
            // Said as of any function.
            return None;
        }
        let name = token(n);
        n += 1;
        let mut generics = Vec::new();
        if kind(n) == TokenKind::LessThan {
            let mut depth = 0;
            loop {
                match kind(n) {
                    TokenKind::LessThan => depth += 1,
                    TokenKind::GreaterThan => depth -= 1,
                    TokenKind::Eof => return None,
                    _ => {}
                }
                generics.push(token(n));
                n += 1;
                if depth == 0 {
                    break;
                }
            }
        }
        if kind(n) != TokenKind::OpenParen {
            return None;
        }
        n += 1;

        let mut params: Vec<Given> = Vec::new();
        let mut problem = Ok(());
        let mut depth = 0usize;
        // Whether what's read is a parameter's default, not its type.
        let mut in_default = false;
        loop {
            match kind(n) {
                TokenKind::Eof => return None,
                TokenKind::CloseParen if depth == 0 => break,
                TokenKind::OpenParen | TokenKind::OpenBracket | TokenKind::OpenBrace => depth += 1,
                TokenKind::CloseParen | TokenKind::CloseBracket | TokenKind::CloseBrace => {
                    depth = depth.saturating_sub(1)
                }
                _ => {}
            }
            // `mut n:` or `n:`, outside any brackets, is the next parameter.
            let mutable = kind(n) == TokenKind::Mut;
            let named = n + usize::from(mutable);
            if depth == 0 && kind(named) == TokenKind::Ident && kind(named + 1) == TokenKind::Colon
            {
                params.push(Given {
                    name: token(named),
                    mutable,
                    ty: Vec::new(),
                    default: Vec::new(),
                });
                in_default = false;
                n = named + 2;
                continue;
            }
            if depth == 0 && kind(n) == TokenKind::Out {
                problem = wrong(
                    token(n).span,
                    msg![
                        "a function that ",
                        code(som_lang::YIELDS_KEYWORD),
                        " can't have an ",
                        code("out"),
                        " parameter"
                    ],
                    msg!["it's done only later: have it return the value, or yield it"],
                );
                break;
            }
            let Some(param) = params.last_mut() else {
                // Not a parameter: said as of any function.
                return None;
            };
            if depth == 0 && kind(n) == TokenKind::Equals {
                in_default = true;
            } else {
                match in_default {
                    true => param.default.push(token(n)),
                    false => param.ty.push(token(n)),
                }
            }
            n += 1;
        }
        if let Err((span, title, hint)) = problem {
            self.error_at(span, title, hint);
            return None;
        }
        n += 1;
        for param in &mut params {
            for part in [&mut param.ty, &mut param.default] {
                part.pop_if(|t| t.kind == TokenKind::Comma);
            }
        }

        let mut types = [Vec::new(), Vec::new()];
        for (part, there) in [(0, kind(n) == TokenKind::Arrow), (1, true)] {
            if part == 1 && !is_word(n, som_lang::YIELDS_KEYWORD) || !there {
                continue;
            }
            n += 1;
            let mut depth = 0usize;
            loop {
                match kind(n) {
                    TokenKind::Eof => return None,
                    TokenKind::OpenBrace | TokenKind::Equals if depth == 0 => break,
                    TokenKind::Ident
                        if depth == 0
                            && (is_word(n, som_lang::YIELDS_KEYWORD)
                                || is_word(n, som_lang::WHERE_KEYWORD)) =>
                    {
                        break;
                    }
                    TokenKind::OpenParen | TokenKind::OpenBracket => depth += 1,
                    TokenKind::CloseParen | TokenKind::CloseBracket => {
                        depth = depth.saturating_sub(1)
                    }
                    _ => {}
                }
                types[part].push(token(n));
                n += 1;
            }
        }
        if is_word(n, som_lang::WHERE_KEYWORD) {
            self.error_at(
                token(n).span,
                msg![
                    "a function that ",
                    code(som_lang::YIELDS_KEYWORD),
                    " can't have a ",
                    code("where")
                ],
                msg![
                    "say it where the type parameter is: ",
                    code("fn each<T is Copy>(…)")
                ],
            );
            return None;
        }
        if kind(n) != TokenKind::OpenBrace {
            self.error_at(
                token(n).span,
                msg![
                    "the body of a function that ",
                    code(som_lang::YIELDS_KEYWORD),
                    " is a block"
                ],
                msg![
                    "put it between ",
                    code("{"),
                    " and ",
                    code("}"),
                    ", right after what it returns and yields"
                ],
            );
            return None;
        }
        let from = solid[n] + 1;
        let end = self.closing_brace(from);
        let [returns, yields] = types;
        let parts = Parts {
            name,
            generics,
            params,
            returns,
            yields,
            body: self.tokens[from..end].to_vec(),
        };
        Some((parts, (end + 1).min(self.tokens.len() - 1)))
    }

    /// Goes past the function at the parser's position, its body and all.
    pub(crate) fn skip_function(&mut self) {
        let open =
            (self.pos..self.tokens.len()).find(|&i| self.tokens[i].kind == TokenKind::OpenBrace);
        let end = open.map_or(self.tokens.len(), |open| self.closing_brace(open + 1) + 1);
        self.pos = end.min(self.tokens.len() - 1);
        self.skip_trivia();
    }

    fn write_coroutine(&mut self, parts: Parts) -> Vec<Token> {
        let Parts {
            name,
            generics,
            params,
            returns,
            yields,
            body,
        } = parts;
        for module in ["coroutine", "mem"] {
            let _ = self.std_path(module, "", &name.span);
        }
        let run = som_ast::nested_name(&name.text, "run");
        let (kept, lent): (Vec<&Given>, Vec<&Given>) = params.iter().partition(|p| !p.is_lent());
        self.coroutines.insert(
            run.clone().into(),
            Coroutine {
                lent: lent.iter().map(|p| ident(&p.name)).collect(),
                returns: !returns.is_empty(),
                yields: !yields.is_empty(),
            },
        );

        let mut w = Writer::new(&name, generics, self.visibility);
        // The function itself: its parameters, but for those it's lent later.
        w.text("fn");
        w.own(std::slice::from_ref(&name));
        w.generics(true);
        w.text("(");
        for param in &kept {
            w.param(param, false);
            if !param.default.is_empty() {
                w.text("=");
                w.own(&param.default);
            }
            w.text(",");
        }
        w.text(") -> COROUTINE");
        w.generics(false);
        w.text("= COROUTINE");
        w.generics(false);
        w.text("{ __place: 0, __dropped: false, __given: GIVEN");
        w.generics(false);
        w.text("{");
        for param in &kept {
            w.copy(std::slice::from_ref(&param.name));
            w.text(":");
            w.copy(std::slice::from_ref(&param.name));
            w.text(",");
        }
        w.text(if yields.is_empty() {
            "} };"
        } else {
            "}, now: none };"
        });

        // What it's called with, until it starts.
        w.text("struct GIVEN");
        w.generics(true);
        w.text("{");
        for param in &kept {
            w.param(param, false);
            w.text(",");
        }
        w.text("}");

        let gives = if returns.is_empty() {
            "it's done"
        } else {
            "what it gives"
        };
        w.doc(&format!(
            "/// `{}` part way: polled until {gives}.",
            name.text
        ));
        w.visibility();
        w.text("struct");
        w.named_type();
        w.generics(true);
        // A `u64`, which leaves it too large for an `any` to hold in itself: it gets larger once it's lowered.
        w.text("{ __place: u64, __dropped: bool, __given: (GIVEN");
        w.generics(false);
        w.text(")?,");
        if !yields.is_empty() {
            w.doc("/// The last thing it yielded: `none` before the first.");
            w.text("pub now: (");
            w.copy(&yields);
            w.text(")?,");
        }
        w.text("}");

        w.text("impl COROUTINE {");
        if returns.is_empty() {
            w.doc("/// Goes on to the next `yield`. Whether that was the end of it: `true` once, when it is.");
        } else {
            w.doc("/// Goes on to the next `yield`. What it gives, the once that it's done, and `none` before and from then on.");
        }
        w.text("pub fn poll(&mut self,");
        w.params(&lent);
        if returns.is_empty() {
            w.text(") -> bool { if self.__place == DONE { return false; } RUN(self,");
            w.names(&lent);
            w.text("); self.__place == DONE }");
        } else {
            w.text(") -> (");
            w.copy(&returns);
            w.text(")? { if self.__place == DONE { return none; } let __made = RUN(self,");
            w.names(&lent);
            w.text(
                "); if self.__place == DONE { return __made; } som::mem::forget(__made); none }",
            );
        }

        w.doc("/// Goes on, `yield` after `yield`, until it's done. Fails the program if [`poll`] already said it was.");
        w.text("pub fn finish(self,");
        w.params(&lent);
        w.text(")");
        if !returns.is_empty() {
            w.text("->");
            w.copy(&returns);
        }
        w.text("{ let mut __co = self; if __co.__place == DONE { som::panic(\"what this coroutine made is already taken\"); } loop {");
        if returns.is_empty() {
            w.text("RUN(&mut __co,");
            w.names(&lent);
            w.text("); if __co.__place == DONE { return; } } } }");
        } else {
            w.text("let __made = RUN(&mut __co,");
            w.names(&lent);
            w.text("); if __co.__place == DONE { return __made; } som::mem::forget(__made); } } }");
        }

        // Half way, it goes on once more, only to leave: what it holds is dropped as at any `return`.
        w.text("impl Drop for COROUTINE { fn drop(&mut self) {");
        w.text("if self.__place == 0 || self.__place == DONE { return; } self.__dropped = true;");
        w.text(if returns.is_empty() {
            "RUN(self,"
        } else {
            "som::mem::forget(RUN(self,"
        });
        for _ in &lent {
            w.text("som::mem::zeroed(),");
        }
        w.text(if returns.is_empty() {
            "); } }"
        } else {
            ")); } }"
        });

        w.text("fn RUN");
        w.generics(true);
        w.text("(__co: &mut COROUTINE");
        w.generics(false);
        w.text(",");
        for param in &lent {
            w.param(param, true);
            w.text(",");
        }
        w.text(")");
        if !returns.is_empty() {
            w.text("->");
            w.copy(&returns);
        }
        w.text("{ __co.__place = DONE; let __given = som::coroutine::taken(&mut __co.__given);");
        for param in &kept {
            w.text(if param.mutable { "let mut" } else { "let" });
            w.copy(std::slice::from_ref(&param.name));
            w.text("= __given.");
            w.copy(std::slice::from_ref(&param.name));
            w.text(";");
        }
        w.own(&body);
        w.text("}");
        w.tokens
    }

    /// At a `yield` in the body of a function that `yields`, or at one that looks like it elsewhere.
    pub(crate) fn at_yield(&self) -> bool {
        self.ident_ahead(0) == Some(som_lang::YIELD_KEYWORD)
            && (self.ctx.coroutine.is_some()
                || self.ctx.in_coroutine
                || !self.starts_line(1)
                    && matches!(
                        self.peek_nth(1),
                        TokenKind::Ident
                            | TokenKind::Int
                            | TokenKind::Float
                            | TokenKind::Text
                            | TokenKind::SelfValue
                    ))
    }

    /// `yield value`, or `yield` alone: `now` is the value, then it stops here. Going on, it leaves if
    /// it's dropped, and has the references it's polled with.
    pub(crate) fn parse_yield(&mut self, start: &Span) -> Option<Id<Expr>> {
        self.advance();
        let alone = self.on_new_line()
            || matches!(
                self.peek(),
                TokenKind::Semicolon
                    | TokenKind::Comma
                    | TokenKind::CloseBrace
                    | TokenKind::CloseParen
                    | TokenKind::CloseBracket
                    | TokenKind::Else
                    | TokenKind::Eof
            );
        let value = match alone {
            true => None,
            false => Some(self.parse_expr()?),
        };
        let span = self.span_from(start);
        let Some(coroutine) = self.ctx.coroutine.clone() else {
            self.error_at(
                span.clone(),
                msg![
                    code(som_lang::YIELD_KEYWORD),
                    " in what doesn't say it ",
                    code(som_lang::YIELDS_KEYWORD)
                ],
                msg![
                    "say so after what the function returns: ",
                    code("fn loads() -> Level yields { … }"),
                    ". A closure or a ",
                    code("@parallel for"),
                    " can't stop half way"
                ],
            );
            return Some(self.ast.exprs.alloc(Expr::Hole, span));
        };

        let mut stmts = Vec::new();
        if let Some(value) = value {
            if coroutine.yields {
                let object = self.var(&hidden("co"), &span);
                let field = Ident {
                    name: som_lang::NOW_FIELD.into(),
                    span: span.clone(),
                };
                let target = self
                    .ast
                    .exprs
                    .alloc(Expr::Field { object, field }, span.clone());
                let at = self.ast.exprs.span(value).clone();
                let assign = self.ast.exprs.alloc(Expr::Assign { target, value }, at);
                stmts.push(self.expr_stmt(assign));
            } else {
                self.error_at(
                    self.ast.exprs.span(value).clone(),
                    msg!["this function doesn't say what it yields"],
                    msg![
                        "say so after what it returns, ",
                        code("fn loads() -> Level yields Loading"),
                        ", or stop with ",
                        code(som_lang::YIELD_KEYWORD),
                        " alone"
                    ],
                );
            }
        }
        let suspend = self.std_call("coroutine", "suspend", Vec::new(), &span);
        let condition = self.ast.exprs.alloc(suspend, span.clone());
        // Of no length: the code doesn't say it, so nothing found points to it.
        let quiet = span.before();
        let left = coroutine.returns.then(|| {
            let zeroed = self.std_call("mem", "zeroed", Vec::new(), &quiet);
            self.ast.exprs.alloc(zeroed, quiet.clone())
        });
        let leave = self.ast.stmts.alloc(Stmt::Return(left), quiet.clone());
        let dropped = Stmt::If {
            condition,
            then: vec![leave],
            otherwise: None,
        };
        stmts.push(self.ast.stmts.alloc(dropped, span.clone()));
        for lent in &coroutine.lent {
            let given = self.var(&lent.name, &quiet);
            let again = self.std_call("coroutine", "again", vec![given], &quiet);
            let value = self.ast.exprs.alloc(again, quiet.clone());
            let target = self.var(&lent.name, &quiet);
            let assign = self
                .ast
                .exprs
                .alloc(Expr::Assign { target, value }, quiet.clone());
            stmts.push(self.expr_stmt(assign));
        }
        Some(
            self.ast
                .exprs
                .alloc(Expr::Block { stmts, value: None }, span),
        )
    }

    fn var(&mut self, name: &str, span: &Span) -> Id<Expr> {
        let path = Path {
            segments: vec![Ident {
                name: name.into(),
                span: span.clone(),
            }],
            written: None,
        };
        self.ast.exprs.alloc(Expr::Var(path), span.clone())
    }
}

fn ident(token: &Token) -> Ident {
    Ident {
        name: token.text.clone(),
        span: token.span.clone(),
    }
}

/// `name` as no code can write it.
fn hidden(name: &str) -> String {
    format!(" {name}")
}

/// The tokens written out so far.
struct Writer {
    tokens: Vec<Token>,
    /// The function's name.
    name: Token,
    /// Where what the code doesn't say is: at the name, of no length, so nothing found points to it.
    quiet: Span,
    generics: Vec<Token>,
    visibility: som_ast::Visibility,
}

impl Writer {
    fn new(name: &Token, generics: Vec<Token>, visibility: som_ast::Visibility) -> Writer {
        Writer {
            tokens: Vec::new(),
            quiet: name.span.before(),
            name: name.clone(),
            generics,
            visibility,
        }
    }

    /// `code`, with the coroutine's names in it: `COROUTINE`, `GIVEN`, `RUN`, `DONE` and `__hidden` ones.
    fn text(&mut self, code: &str) {
        for mut token in lex(Arc::new(Source::from_raw(code))) {
            if token.kind == TokenKind::Eof
                || token.kind.is_trivia() && token.kind != TokenKind::Comment
            {
                continue;
            }
            let owner = &self.name.text;
            token.text = match &*token.text {
                "COROUTINE" => som_ast::nested_name(owner, som_lang::COROUTINE_TYPE).into(),
                "GIVEN" => som_ast::nested_name(owner, "given").into(),
                "RUN" => som_ast::nested_name(owner, "run").into(),
                "DONE" => {
                    token.kind = TokenKind::Int;
                    som_lang::COROUTINE_DONE.to_string().into()
                }
                text => match text.strip_prefix(HIDDEN) {
                    Some(name) => hidden(name).into(),
                    None => text.into(),
                },
            };
            token.span = self.quiet.clone();
            self.tokens.push(token);
        }
    }

    fn doc(&mut self, comment: &str) {
        self.text(comment);
    }

    /// The struct's name where it's declared: at the function's.
    fn named_type(&mut self) {
        self.text("COROUTINE");
        if let Some(token) = self.tokens.last_mut() {
            token.span = self.name.span.clone();
        }
    }

    /// What's written, where it's written.
    fn own(&mut self, tokens: &[Token]) {
        self.tokens.extend(tokens.iter().cloned());
    }

    /// What's written, somewhere else too: laid out there, on one line.
    fn copy(&mut self, tokens: &[Token]) {
        self.tokens.extend(tokens.iter().map(|t| Token {
            layout: Some(self.quiet.clone()),
            ..t.clone()
        }));
    }

    fn visibility(&mut self) {
        self.text(match self.visibility {
            som_ast::Visibility::Private => "",
            som_ast::Visibility::Module => "mod",
            som_ast::Visibility::Package => "pkg",
            som_ast::Visibility::Public => "pub",
        });
    }

    /// `<T is Hash, N: usize>` where they're `declared`, and `<T, N>` elsewhere.
    fn generics(&mut self, declared: bool) {
        let generics = self.generics.clone();
        if declared {
            self.copy(&generics);
            return;
        }
        let mut depth = 0;
        for (i, token) in generics.iter().enumerate() {
            match token.kind {
                TokenKind::LessThan => depth += 1,
                TokenKind::GreaterThan => depth -= 1,
                _ => {}
            }
            let first =
                i > 0 && matches!(generics[i - 1].kind, TokenKind::LessThan | TokenKind::Comma);
            if depth == 1 && first && token.kind == TokenKind::Ident {
                self.text(if i == 1 { "<" } else { "," });
                self.copy(std::slice::from_ref(token));
            }
        }
        if !generics.is_empty() {
            self.text(">");
        }
    }

    fn param(&mut self, param: &Given, mutable: bool) {
        if mutable {
            self.text("mut");
        }
        self.copy(std::slice::from_ref(&param.name));
        self.text(":");
        self.copy(&param.ty);
    }

    fn params(&mut self, params: &[&Given]) {
        for param in params {
            self.param(param, false);
            self.text(",");
        }
    }

    fn names(&mut self, params: &[&Given]) {
        for param in params {
            self.copy(std::slice::from_ref(&param.name));
            self.text(",");
        }
    }
}
