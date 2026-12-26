//! Lays out som source the one way: `som format`, and the editor's formatting.
//!
//! What's laid out is the file's tokens, not its syntax tree, which leaves out what isn't
//! compiled (an `@if`'s other branches, for a system) and comments. The tree only says which
//! `{` holds a struct's fields rather than a block. New lines end statements and separate items,
//! so laying a file out could change what it means: each layout is parsed again, and kept only
//! if it's the same program, the same tokens, and laid out again, the same text.
//!
//! Before that, a type named in its own impl block is written `Self`, and `impl<T> List<T>` is `impl List`.

mod doc;
mod layout;
mod lines;
mod tokens;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use som_ast::{Ast, Expr, Pattern, PatternFields};
use som_base::Source;
use som_lexer::{Token, TokenKind};

use layout::{Kind, Layout};

pub struct Options {
    /// How long a line may be, in characters.
    pub width: usize,
    /// How far a level is indented, in spaces.
    pub indent: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            width: 120,
            indent: 4,
        }
    }
}

#[derive(Debug)]
pub enum Error {
    /// It doesn't parse: nothing is changed. The first error, and how many there are.
    Parse { first: String, count: usize },
    /// Every way of laying it out changed what it means: a bug here. Why the last failed.
    Unsafe(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Parse { first, count: 1 } => write!(f, "it doesn't parse: {first}"),
            Error::Parse { first, count } => {
                write!(f, "it doesn't parse: {first} (and {} more)", count - 1)
            }
            Error::Unsafe(why) => write!(f, "laying it out would change it ({why})"),
        }
    }
}

/// `source` laid out. Unchanged if it's laid out already.
pub fn format(source: &str, options: &Options) -> Result<String, Error> {
    format_report(source, options).map(|f| f.text)
}

pub struct Formatted {
    pub text: String,
    /// Whether its lines had to be kept as they were, only indented and spaced: a comment
    /// in the middle of an expression, or a layout that would have changed it. Why, if so.
    pub lines_kept: Option<String>,
}

pub fn format_report(source: &str, options: &Options) -> Result<Formatted, Error> {
    let source = as_said_shortest(source.replace("\r\n", "\n"));
    let original = Parsed::reference(&source);
    if let Some(first) = original.errors.first() {
        return Err(Error::Parse {
            first: first.clone(),
            count: original.errors.len(),
        });
    }
    let mut why = String::new();
    for way in [Way::Layout, Way::Lines] {
        let Some(laid_out) = way.apply(&source, &original, options) else {
            why = "comments where they can't be placed".into();
            continue;
        };
        match check(&original, &laid_out, way, options) {
            Ok(()) => {
                let lines_kept = (way == Way::Lines).then(|| why.clone());
                return Ok(Formatted {
                    text: laid_out,
                    lines_kept,
                });
            }
            Err(reason) => why = reason,
        }
    }
    Err(Error::Unsafe(why))
}

/// `source` with `Self` where a type is named in its own impl block, and without the parameters an impl
/// needn't write. As it is if it doesn't parse, or wouldn't then.
fn as_said_shortest(source: String) -> String {
    let parse = |text: &str| som_parser::parse(Arc::new(Source::from_raw(text)));
    let (ast, errors) = parse(&source);
    let own = som_parser::could_be_self(&ast).into_iter().map(|span| (span, som_lang::SELF_TYPE.to_string()));
    let params = som_parser::needless_impl_params(&ast).into_iter().map(|p| (p.header, p.shorter));
    let mut edits: Vec<_> = own.chain(params).collect();
    if !errors.is_empty() || edits.is_empty() {
        return source;
    }
    edits.sort_by_key(|(span, _)| std::cmp::Reverse(span.start_offset));
    let mut written = source.clone();
    for (span, text) in edits {
        written.replace_range(span.start_offset..span.start_offset + span.length, &text);
    }
    match parse(&written).1.is_empty() {
        true => written,
        false => source,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// Lines joined and broken to fit.
    Layout,
    /// The lines as they are, indented and spaced.
    Lines,
}

impl Way {
    fn apply(self, source: &str, parsed: &Parsed, options: &Options) -> Option<String> {
        let dropped: HashSet<usize> = parsed.needless_semicolons.iter().copied().collect();
        let toks = tokens::tokens(source, &parsed.tokens, &dropped);
        if toks.is_empty() {
            return Some(String::new());
        }
        match self {
            Way::Layout => {
                let doc = Layout::new(&toks, &parsed.braces).file().ok()?;
                Some(doc::print(&doc, options.width, options.indent))
            }
            Way::Lines => Some(lines::lines(&toks, options.indent)),
        }
    }
}

/// What's compared before and after.
struct Parsed {
    errors: Vec<String>,
    tokens: Vec<Token>,
    dump: String,
    needless_semicolons: Vec<usize>,
    braces: HashMap<usize, Kind>,
}

impl Parsed {
    /// `source` parsed, with the syntax tree it has without the `;`s that do nothing, which
    /// is what it's compared with: a block's last line without one is its value in the tree,
    /// though it's the same program.
    fn reference(source: &str) -> Parsed {
        let mut parsed = Parsed::of(source);
        if parsed.needless_semicolons.is_empty() || !parsed.errors.is_empty() {
            return parsed;
        }
        let mut stripped = source.to_string();
        for &at in parsed.needless_semicolons.iter().rev() {
            stripped.remove(at);
        }
        let without = Parsed::of(&stripped);
        if without.errors.is_empty() {
            parsed.dump = without.dump;
        }
        parsed
    }

    fn of(source: &str) -> Parsed {
        let file = Arc::new(Source::from_raw(source));
        let tokens = som_lexer::lex(file.clone());
        let (ast, errors) = som_parser::parse_as_written(file);
        let mut needless_semicolons: Vec<usize> = (som_parser::needless_semicolons(&ast).iter())
            .map(|span| span.start_offset)
            .collect();
        // Once each: an `@for`'s body is written out once for each value.
        needless_semicolons.sort_unstable();
        needless_semicolons.dedup();
        let braces = braces(&ast, &tokens);
        Parsed {
            errors: (errors.iter())
                .map(|e| format!("{} at {}:{}", e.message.plain(), e.span.start.line, e.span.start.col))
                .collect(),
            dump: ast.dump(),
            tokens,
            needless_semicolons,
            braces,
        }
    }

    /// The tokens that say what the program is: not whitespace, nor the `,` and `;` that
    /// new lines can stand for. Comments without the space at their ends.
    fn meaningful(&self) -> Vec<(TokenKind, &str)> {
        (self.tokens.iter())
            .filter(|t| {
                !matches!(
                    t.kind,
                    TokenKind::Whitespace | TokenKind::Eof | TokenKind::Comma | TokenKind::Semicolon
                )
            })
            .map(|t| (t.kind, t.text.trim()))
            .collect()
    }
}

/// Which `{`s hold a struct's fields, written out, matched or declared, by where they are.
fn braces(ast: &Ast, tokens: &[Token]) -> HashMap<usize, Kind> {
    let mut opening: HashMap<usize, usize> = HashMap::new();
    let mut stack = Vec::new();
    let mut opens = Vec::new();
    for token in tokens {
        match token.kind {
            TokenKind::OpenBrace => {
                stack.push(token.span.start_offset);
                opens.push(token.span.start_offset);
            }
            TokenKind::CloseBrace => {
                if let Some(open) = stack.pop() {
                    opening.insert(token.span.start_offset, open);
                }
            }
            _ => {}
        }
    }
    let end = |span: &som_base::Span| span.start_offset + span.length;
    let mut kinds = HashMap::new();
    for (id, _) in ast.structs.iter() {
        let span = ast.structs.span(id);
        for &open in opens.iter().filter(|&&o| o >= span.start_offset && o < end(span)) {
            kinds.insert(open, Kind::Fields);
        }
    }
    let mut closed_by = |span: &som_base::Span, kind: Kind| {
        if let Some(&open) = end(span).checked_sub(1).and_then(|close| opening.get(&close)) {
            kinds.insert(open, kind);
        }
    };
    for (id, expr) in ast.exprs.iter() {
        if matches!(expr, Expr::Construct { .. }) {
            closed_by(ast.exprs.span(id), Kind::List);
        }
        if matches!(expr, Expr::Match { .. }) {
            closed_by(ast.exprs.span(id), Kind::Arms);
        }
    }
    for (id, pattern) in ast.patterns.iter() {
        if let Pattern::Variant {
            fields: PatternFields::Named { .. },
            ..
        } = pattern
        {
            closed_by(ast.patterns.span(id), Kind::List);
        }
    }
    // A block inside a struct's declaration, in a field's default, is still one.
    for (id, expr) in ast.exprs.iter() {
        if matches!(expr, Expr::Block { .. }) {
            kinds.remove(&ast.exprs.span(id).start_offset);
        }
    }
    kinds
}

fn check(original: &Parsed, laid_out: &str, way: Way, options: &Options) -> Result<(), String> {
    let again = Parsed::of(laid_out);
    if let Some(first) = again.errors.first() {
        return Err(format!("it no longer parses: {first}"));
    }
    if again.dump != original.dump {
        return Err("it parses as another program".into());
    }
    if again.meaningful() != original.meaningful() {
        return Err("its tokens changed".into());
    }
    if way.apply(laid_out, &again, options).as_deref() != Some(laid_out) {
        return Err("laying it out again changes it".into());
    }
    Ok(())
}

/// Each way of laying `source` out, what it gave, and why it wasn't kept: for finding what
/// goes wrong (`examples/one.rs`).
#[doc(hidden)]
pub fn attempts(source: &str, options: &Options) -> Vec<(String, Option<String>, Option<String>)> {
    let source = as_said_shortest(source.replace("\r\n", "\n"));
    let original = Parsed::reference(&source);
    [(Way::Layout, "layout"), (Way::Lines, "lines")]
        .into_iter()
        .map(|(way, name)| {
            let text = way.apply(&source, &original, options);
            let why = text.as_ref().and_then(|t| check(&original, t, way, options).err());
            (name.to_string(), text, why)
        })
        .collect()
}

/// The syntax tree's dump of `source`, as compared.
#[doc(hidden)]
pub fn dump(source: &str) -> String {
    Parsed::of(source).dump
}
