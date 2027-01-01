//! Tokens to syntax tree: recursive descent, a Pratt parser for expressions, and error
//! recovery at expression, statement and declaration level.

mod collected;
mod context;
mod coroutine;
mod cursor;
mod error;
mod expand;
mod expr;
mod foreign;
mod grammar;
mod impl_params;
mod impls;
mod item;
mod parallel;
mod parens;
mod report;
mod self_type;
mod std_call;
mod stmt;
mod task;
mod variant;
mod tuple;
mod ty;

pub use error::ParseError;
pub use parens::{needless_parens, paren_replacement};
pub use impl_params::{ImplParams, needless_impl_params};
pub use self_type::could_be_self;
pub use expand::{expand_for_new_structs, expand_reflected};
pub use impls::settle_impls;

use som_ast::{Ast, Item, Visibility};
use som_base::{Source, Span};
use som_lexer::{Token, lex};
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;

use context::{Context, MemberConditions, PendingWheres};

/// The `;`s of the program's own code, not its libraries', that could be left out.
pub fn needless_semicolons(ast: &Ast) -> Vec<som_base::Span> {
    (ast.needless_semicolons.iter())
        .filter(|s| s.unit == ast.unit)
        .map(|s| s.span.clone())
        .collect()
}

/// The `,`s in lists of the program's own code, not its libraries', that could be left out.
pub fn needless_commas(ast: &Ast) -> Vec<som_base::Span> {
    (ast.needless_commas.iter())
        .filter(|s| s.unit == ast.unit)
        .map(|s| s.span.clone())
        .collect()
}

/// The `///` comments of the program's own code that document nothing: above a statement,
/// or with nothing after them in a block or the file.
pub fn stray_docs(ast: &Ast) -> Vec<som_base::Span> {
    (ast.stray_docs.iter())
        .filter(|s| s.unit == ast.unit)
        .map(|s| s.span.clone())
        .collect()
}

/// Parses a single source as the root module of a new program.
pub fn parse(source: Arc<Source>) -> (Ast, Vec<ParseError>) {
    let (mut ast, mut errors) = parse_as_written(source);
    errors.extend(settle_impls(&mut ast));
    (ast, errors)
}

/// [`parse`], without asking what its impls are of: only whether it's written right, for laying it out.
pub fn parse_as_written(source: Arc<Source>) -> (Ast, Vec<ParseError>) {
    let mut ast = Ast::default();
    let root = ast.add_module("", PathBuf::new());
    let errors = parse_file(source, &mut ast, root);
    (ast, errors)
}

/// Parses one source file, adding its items to an existing module of `ast`.
pub fn parse_file(source: Arc<Source>, ast: &mut Ast, module: som_ast::ModuleId) -> Vec<ParseError> {
    ast.modules[module].files.push(source.clone());
    let mut parser = Parser::new(lex(source), ast, module);
    parser.report_foreign_comments();
    parser.skip_trivia();
    parser.parse_program();
    parser.errors
}

/// Parses `@package.som` into `module`: its items, then its loose statements as the body of
/// `@package`, which gives the `Package` they end in; with `som::package` used, and
/// `@package text` giving it as its `written` prop writes it.
pub fn parse_package(source: Arc<Source>, ast: &mut Ast, module: som_ast::ModuleId) -> Vec<ParseError> {
    ast.modules[module].files.push(source.clone());
    let start = Span::empty(source.clone());
    let mut parser = Parser::new(lex(source), ast, module);
    parser.package = true;
    parser.report_foreign_comments();
    parser.skip_trivia();
    parser.parse_program();
    parser.package_items(start);
    parser.errors
}

/// How many times the parser can look at a token without taking one: past it, it's stuck in a
/// loop, and stops at once rather than filling memory.
const FUEL: u32 = 10_000;

struct Parser<'a> {
    tokens: Vec<Token>,
    pos: usize,
    /// Looks left before the parser counts as stuck, refilled by taking a token.
    fuel: Cell<u32>,
    ast: &'a mut Ast,
    module: som_ast::ModuleId,
    errors: Vec<ParseError>,
    /// After an error, until a token is taken as expected: what's wrong meanwhile is likely
    /// the first error's echo, so it isn't reported.
    in_recovery: bool,
    ctx: Context,
    /// The `if` or `match` about to be read has an `@variant` before it.
    variant: bool,
    /// The `pub` or `mod` just read, for the item, method or field after it to take.
    visibility: Visibility,
    wheres: PendingWheres,
    when: MemberConditions,
    /// The traits the trait being read builds on, which its methods' `Self` implements.
    trait_supers: Vec<som_ast::Path>,
    /// Statements that follow the one just read, in the same block: the rest of a
    /// `let (a, b) = (1, 2);`.
    following: Vec<som_ast::Id<som_ast::Stmt>>,
    /// The `@contract`s above each variant of the enum being read.
    variant_facts: Vec<Vec<som_ast::Id<som_ast::Expr>>>,
    /// The defaults of each variant's fields in the enum being read: the field, its value, and the type
    /// read again for the function that gives it.
    variant_defaults: Vec<Vec<(usize, som_ast::Id<som_ast::Expr>, som_ast::Id<som_ast::TypeExpr>)>>,
    /// The type of the values of the enum being read, `i32` in `enum Key: i32`.
    variant_values: Option<item::struct_enum::ValueType>,
    /// While a struct field's type is read: what an `enum { … }` in it is.
    inline_enum: Option<item::struct_enum::InlineEnum>,
    /// The defaults in the parameter list just read, for the function they're in to take.
    param_defaults: Vec<item::ParamDefault>,
    /// The functions made of the last function's defaults, for what holds it to take.
    default_funcs: Vec<som_ast::Id<som_ast::Func>>,
    /// The functions the attributes just parsed give their values by, for the module.
    attribute_values: Vec<som_ast::Id<som_ast::Func>>,
    /// Reading a copy an `@for` wrote out: its needless `;`s and `,`s were noted where it's
    /// written, maybe in another unit.
    written_out: bool,
    /// The functions written out for the bodies of those that `yields`, by name, still to be read.
    coroutines: std::collections::HashMap<Box<str>, coroutine::Coroutine>,
    /// Reading `@package.som`: its loose statements give its `Package`.
    package: bool,
}

impl<'a> Parser<'a> {
    /// `tokens` end in an `Eof`.
    fn new(tokens: Vec<Token>, ast: &'a mut Ast, module: som_ast::ModuleId) -> Self {
        Parser {
            tokens,
            pos: 0,
            fuel: Cell::new(FUEL),
            ast,
            module,
            errors: Vec::new(),
            in_recovery: false,
            ctx: Context::default(),
            variant: false,
            visibility: Visibility::Private,
            wheres: PendingWheres::default(),
            when: MemberConditions::default(),
            trait_supers: Vec::new(),
            following: Vec::new(),
            variant_facts: Vec::new(),
            variant_defaults: Vec::new(),
            variant_values: None,
            inline_enum: None,
            param_defaults: Vec::new(),
            default_funcs: Vec::new(),
            attribute_values: Vec::new(),
            written_out: false,
            coroutines: Default::default(),
            package: false,
        }
    }

    fn add_item(&mut self, item: Item) {
        self.ast.modules[self.module].items.push(item);
    }
}

/// Something that could be either a statement or a trailing (value) expression.
enum StmtOrExpr {
    Stmt(som_ast::Id<som_ast::Stmt>),
    Expr(som_ast::Id<som_ast::Expr>),
    Error,
}

/// Decimal, `0x` hexadecimal or `0b` binary, with `_` between digits ignored. `None` if it
/// doesn't fit in 128 bits.
pub(crate) fn int_value(text: &str) -> Option<u128> {
    let (digits, radix) = match text.get(..2) {
        Some("0x") => (&text[2..], 16),
        Some("0b") => (&text[2..], 2),
        _ => (text, 10),
    };
    let digits: String = digits.chars().filter(|&c| c != '_').collect();
    u128::from_str_radix(&digits, radix).ok()
}
