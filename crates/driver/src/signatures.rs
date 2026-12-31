//! What the program's own code says that it could say more simply: a `T!` that never fails, a
//! `T?` that always gives a value, a `&mut` nothing changes through, an `any Trait` only one
//! type ever is, iterator calls with a shorter form, an index nothing reads, an `assert` of
//! what's known while compiling, and a value written out that a constant of its type names.
//! Each is a hint: shown with `--hints`. Only for what callers outside the program can't see.

use std::collections::{HashMap, HashSet};

use som_ast::{Ast, BinOp, Child, Expr, Func, Id, Pattern, PatternFields, Stmt, TypeExpr};
use som_base::message::code;
use som_base::{Diagnostic, Fix, Label, Span, msg};
use som_lang::LangStruct;
use som_resolve::{DefId, DefKind, Names, Scopes};
use som_typeck::{Loop, Start, Take, Ty, TypeId, Typed};

use crate::unseen::Unseen;

#[derive(Clone, Debug)]
pub struct Hint {
    pub kind: HintKind,
    /// Where it's shown.
    pub span: Span,
    /// What it's about: a function's or parameter's name, or the code as it's written.
    pub name: String,
    /// What it could be instead: `i32`, `&`, `Dog`, `Color::WHITE`.
    pub instead: String,
    /// The fix's title and edits, if there's one obvious rewrite.
    pub fix: Option<(String, Vec<(Span, String)>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HintKind {
    /// A `T!` function nothing in which fails.
    NeverFails,
    /// A `T?` function that never gives `none`.
    NeverNone,
    /// A `&mut` parameter nothing changes through, nor passes on to change.
    NeedlessMutRef,
    /// An `any Trait` only one type is ever made into.
    OneAnyType,
    /// `xs.where(p).first()`, which is `xs.first(p)`.
    IteratorShortcut,
    /// `for x in xs.with_index()` that never reads `x.index`.
    NeedlessIndex,
    /// `assert(c)` of a `c` known while compiling.
    ConstAssert,
    /// `rgb(1.0, 1.0, 1.0)`, which is `Color::WHITE`.
    NamedConstant,
}

impl Hint {
    pub fn to_diagnostic(&self) -> Diagnostic {
        let name = code(self.name.clone());
        let instead = code(self.instead.clone());
        let (message, label) = match self.kind {
            HintKind::NeverFails => (
                msg!["function ", name, " never fails"],
                msg!["nothing in it fails: it can return ", instead],
            ),
            HintKind::NeverNone => (
                msg!["function ", name, " always returns a value"],
                msg!["it never returns ", code("none"), ": it can return ", instead],
            ),
            HintKind::NeedlessMutRef => (
                msg!["the ", code("&mut"), " of ", name, " isn't needed"],
                msg![
                    "nothing changes it, or passes it on to change: ",
                    instead,
                    " does"
                ],
            ),
            HintKind::OneAnyType => (
                msg![name, " is only ever a ", instead.clone()],
                msg![
                    "no other type becomes one: ",
                    instead,
                    ", or a generic, would do without the heap"
                ],
            ),
            HintKind::IteratorShortcut => (
                msg![name, " can be written ", instead],
                msg!["it does the same in one call"],
            ),
            HintKind::NeedlessIndex => (
                msg![code(".with_index()"), " isn't needed"],
                msg!["nothing reads ", code(format!("{}.index", self.name))],
            ),
            HintKind::ConstAssert => (
                msg!["this can be written ", instead],
                msg!["it always holds, so it can be checked while compiling"],
            ),
            HintKind::NamedConstant => (
                msg![name, " can be written ", instead],
                msg!["the same value has a name"],
            ),
        };
        let mut diagnostic =
            Diagnostic::hint(message).with_label(Label::primary(self.span.clone(), label));
        if let Some((title, edits)) = &self.fix {
            diagnostic = diagnostic.with_fix(Fix {
                title: msg![title.clone()],
                edits: edits.clone(),
            });
        }
        diagnostic
    }
}

/// What an expression or statement is part of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Parent {
    Expr(Id<Expr>),
    Stmt(Id<Stmt>),
}

/// The program's own code, with what each part is in.
struct Tree<'a> {
    ast: &'a Ast,
    names: &'a Names,
    typed: &'a Typed,
    parents: HashMap<Id<Expr>, Parent>,
    stmt_parents: HashMap<Id<Stmt>, Parent>,
    /// The function each expression is in, and the innermost closure, if any.
    owners: HashMap<Id<Expr>, (Id<Func>, Option<Id<Expr>>)>,
    /// The program's own files.
    files: HashSet<String>,
    /// Whether it's a program, with a `main`: not a library, whose `pub` items others use.
    program: bool,
    /// The branches of `@if`s that weren't checked.
    unseen: &'a Unseen,
}

impl<'a> Tree<'a> {
    fn new(ast: &'a Ast, names: &'a Names, typed: &'a Typed, unseen: &'a Unseen) -> Self {
        let files: HashSet<String> = (ast.modules.iter_with_ids())
            .filter(|(m, _)| mine(ast, *m))
            .flat_map(|(_, module)| module.files.iter().map(|f| f.identifier().to_string()))
            .collect();
        let mut tree = Tree {
            ast,
            names,
            typed,
            parents: HashMap::new(),
            stmt_parents: HashMap::new(),
            owners: HashMap::new(),
            files,
            program: (ast.funcs.iter()).any(|(f, func)| mine(ast, f) && &*func.name.name == "main"),
            unseen,
        };
        for (f, func) in ast.funcs.iter() {
            if !mine(ast, f) {
                continue;
            }
            let roots = (func.body.iter().copied())
                .chain(func.requires.iter().map(|w| w.condition))
                .chain(func.ensures.iter().map(|w| w.condition));
            let mut stack: Vec<(Child, Option<Parent>, Option<Id<Expr>>)> =
                roots.map(|e| (Child::Expr(e), None, None)).collect();
            while let Some((child, parent, closure)) = stack.pop() {
                match child {
                    Child::Expr(e) => {
                        if let Some(p) = parent {
                            tree.parents.insert(e, p);
                        }
                        tree.owners.insert(e, (f, closure));
                        let inner = match ast.exprs[e] {
                            Expr::Closure { .. } => Some(e),
                            _ => closure,
                        };
                        ast.exprs[e]
                            .for_each_child(|c| stack.push((c, Some(Parent::Expr(e)), inner)));
                    }
                    Child::Stmt(s) => {
                        if let Some(p) = parent {
                            tree.stmt_parents.insert(s, p);
                        }
                        ast.stmts[s]
                            .for_each_child(|c| stack.push((c, Some(Parent::Stmt(s)), closure)));
                    }
                }
            }
        }
        tree
    }

    fn parent(&self, e: Id<Expr>) -> Option<Parent> {
        self.parents.get(&e).copied()
    }

    fn own(&self, span: &Span) -> bool {
        span.length > 0 && self.files.contains(span.source.identifier())
    }

    /// The expressions of `f`'s own code, not of closures in it.
    fn exprs_of(&self, f: Id<Func>) -> impl Iterator<Item = Id<Expr>> + '_ {
        (self.owners.iter())
            .filter(move |(_, (g, closure))| *g == f && closure.is_none())
            .map(|(&e, _)| e)
    }

    fn is_struct(&self, ty: TypeId, lang: LangStruct) -> bool {
        matches!(self.typed.ty(ty), Ty::Struct(def, _) if Some(*def) == self.names.lang_struct(lang))
    }

    fn is_optional(&self, ty: TypeId) -> bool {
        matches!(self.typed.ty(ty), Ty::Optional(_))
    }

    /// The function `def` is, if it's one.
    fn func_of(&self, def: Option<DefId>) -> Option<Id<Func>> {
        match self.names.def(def?).kind {
            DefKind::Func(f) => Some(f),
            _ => None,
        }
    }

    /// The function call `e` calls, by name or as a method.
    fn called(&self, e: Id<Expr>) -> Option<Id<Func>> {
        match &self.ast.exprs[e] {
            Expr::Call { .. } => self.func_of(self.typed.callee(e, self.names)),
            Expr::MethodCall { .. } => self.func_of(self.typed.method(e)),
            _ => None,
        }
    }

    /// Whether `def` is the standard library's.
    fn is_std(&self, def: DefId) -> bool {
        *self.ast.modules[self.names.def(def).module].unit == *som_ast::STD_UNIT
    }

    /// Whether `f`'s signature is the program's own to change: a function of its own with a
    /// body, not a trait's or what one says, nor `main`, a shader or a test, and never used as
    /// a value, where a function of its type is expected.
    fn changeable(&self, f: Id<Func>, values: &HashSet<Id<Func>>) -> bool {
        let func = &self.ast.funcs[f];
        let in_trait_impl =
            (self.names.impl_of(f)).is_some_and(|i| self.names.impls[i].trait_.is_some());
        // A library's `pub` functions are what its users call.
        let module = self.names.def(self.names.func(f)).module;
        let api = func.visibility == som_ast::Visibility::Public
            && (!self.ast.modules[module].unit.is_empty() || !self.program);
        mine(self.ast, f)
            && !api
            && func.body.is_some()
            && !func.in_trait
            && !in_trait_impl
            && !func.test
            && &*func.name.name != "main"
            && func.link_name.is_none()
            && !self.typed.is_per_instance(f)
            && !values.contains(&f)
            // Called, or written again, in a branch for another system, which a change to its
            // signature would leave as it is.
            && !self.unseen.names(&func.name.name)
            && self.own(&func.name.span)
            && *func.name.span.get_text() == *func.name.name
    }

    /// Every call of `f`, wherever it is; `None` if one is where the program's code isn't.
    fn calls_of(&self, f: Id<Func>) -> Option<Vec<Id<Expr>>> {
        let mut calls = Vec::new();
        for (e, expr) in self.ast.exprs.iter() {
            if !matches!(expr, Expr::Call { .. } | Expr::MethodCall { .. }) {
                continue;
            }
            let is_call = match expr {
                Expr::Call { .. } => self.typed.callee(e, self.names) == Some(self.names.func(f)),
                _ => self.typed.method(e) == Some(self.names.func(f)),
            };
            if is_call {
                if !mine(self.ast, e) || !self.owners.contains_key(&e) {
                    return None;
                }
                calls.push(e);
            }
        }
        Some(calls)
    }

    /// Whether `e` is what its function gives: its body's value, through blocks, `if`s and
    /// `match`es, or a `return`'s. `None` if a closure gives it.
    fn given_by(&self, mut e: Id<Expr>) -> Option<Id<Func>> {
        let (f, closure) = *self.owners.get(&e)?;
        if closure.is_some() {
            return None;
        }
        loop {
            match self.parent(e) {
                None => return (self.ast.funcs[f].body == Some(e)).then_some(f),
                Some(Parent::Stmt(s)) => {
                    return matches!(self.ast.stmts[s], Stmt::Return(_)).then_some(f);
                }
                Some(Parent::Expr(p)) => match &self.ast.exprs[p] {
                    Expr::Block { value: Some(v), .. } if *v == e => e = p,
                    Expr::Conditional {
                        then, otherwise, ..
                    } if *then == e || *otherwise == e => e = p,
                    Expr::Match { arms, .. } if arms.iter().any(|a| a.body == e) => e = p,
                    _ => return None,
                },
            }
        }
    }
}

fn mine<T>(ast: &Ast, id: Id<T>) -> bool {
    id.unit() == ast.unit
}

fn end(span: &Span) -> usize {
    span.start_offset + span.length
}

fn between(from: &Span, to: &Span) -> Option<Span> {
    let (start, finish) = (end(from), end(to));
    (from.source.identifier() == to.source.identifier() && start <= finish)
        .then(|| Span::from_range(start..finish, from.source.clone()))
}

/// Everything in the program's own code that could be written more simply, in the order it's
/// written.
pub(crate) fn find(ast: &Ast, names: &Names, typed: &Typed, unseen: &Unseen) -> Vec<Hint> {
    let tree = Tree::new(ast, names, typed, unseen);
    // Functions named as values: their types are what's expected where they're used.
    let values: HashSet<Id<Func>> = (ast.exprs.iter())
        .filter(|(_, e)| matches!(e, Expr::Var(_)))
        .filter_map(|(e, _)| {
            tree.func_of(typed.callee(e, names))
                .or_else(|| tree.func_of(names.expr(e)))
        })
        .collect();
    let mut found = Vec::new();
    never_fails(&tree, &values, &mut found);
    never_none(&tree, &values, &mut found);
    needless_mut_refs(&tree, &values, &mut found);
    one_any_type(&tree, &mut found);
    iterator_shortcuts(&tree, &mut found);
    needless_indexes(&tree, &mut found);
    const_asserts(&tree, &mut found);
    found.retain(|h| tree.own(&h.span));
    let mut seen = HashSet::new();
    found.retain(|h| seen.insert((h.kind, key(&h.span))));
    found.sort_by_key(|h| key(&h.span));
    found
}

fn key(span: &Span) -> (String, usize) {
    (span.source.identifier().to_string(), span.start_offset)
}

/// The edit that leaves out what's after `call` in `parent`: the `?`, or the `else …`, of a
/// call that now gives its value as it is. `Some(None)` where nothing need change: it's what a
/// function giving the same kind of value gives. `None` where it isn't simple.
fn caller_edit(
    tree: &Tree,
    call: Id<Expr>,
    gives_same: impl Fn(Id<Func>) -> bool,
) -> Option<Option<(Span, String)>> {
    let ast = tree.ast;
    let removed = |p: Id<Expr>| {
        between(ast.exprs.span(call), ast.exprs.span(p)).map(|s| Some((s, String::new())))
    };
    if let Some(Parent::Expr(p)) = tree.parent(call) {
        match &ast.exprs[p] {
            Expr::Propagate(_) => return removed(p),
            Expr::Fallback { optional, .. } if *optional == call => return removed(p),
            Expr::Recover { failable, .. } if *failable == call => return removed(p),
            _ => {}
        }
    }
    match tree.given_by(call) {
        Some(f) if gives_same(f) => Some(None),
        _ => None,
    }
}

/// The edits at every call of `f`, if each is simple.
fn caller_edits(
    tree: &Tree,
    f: Id<Func>,
    gives_same: impl Fn(Id<Func>) -> bool,
) -> Option<Vec<(Span, String)>> {
    let mut edits = Vec::new();
    for call in tree.calls_of(f)? {
        edits.extend(caller_edit(tree, call, &gives_same)?);
    }
    Some(edits)
}

/// What `f` gives as written, if it's a `T!` or `T?`.
fn gives(tree: &Tree, f: Id<Func>, lang: Option<LangStruct>) -> bool {
    let ret = tree.typed.func(f).ret;
    match lang {
        Some(lang) => tree.is_struct(ret, lang),
        None => tree.is_optional(ret),
    }
}

/// `fn parse() -> i32!` that nothing in fails: its `?`s and `else`s are needless too.
fn never_fails(tree: &Tree, values: &HashSet<Id<Func>>, found: &mut Vec<Hint>) {
    let (ast, typed) = (tree.ast, tree.typed);
    for (f, func) in ast.funcs.iter() {
        if !tree.changeable(f, values) {
            continue;
        }
        let Some(ret) = func.returns else { continue };
        let TypeExpr::Failable { ok, errors: None } = &ast.types[ret] else {
            continue;
        };
        if !gives(tree, f, Some(LangStruct::Outcome))
            || typed.failures.declared.contains_key(&f)
            || !(typed.failures.sets.get(&f)).is_some_and(|s| s.kinds.is_empty() && !s.anything)
        {
            continue;
        }
        // What it gives as a `T!` it was given, other than by calling a function with a body,
        // isn't something what it fails with is worked out from.
        let unknown = tree.exprs_of(f).any(|e| {
            if !typed.is_checked_expr(e) {
                return true;
            }
            if !tree.is_struct(typed.expr(e), LangStruct::Outcome) {
                return false;
            }
            match &ast.exprs[e] {
                Expr::Call { .. } | Expr::MethodCall { .. } => tree
                    .called(e)
                    .is_none_or(|g| ast.funcs[g].body.is_none() || ast.funcs[g].in_trait),
                Expr::Var(_)
                | Expr::Block { .. }
                | Expr::Conditional { .. }
                | Expr::Match { .. } => false,
                _ => true,
            }
        });
        if unknown {
            continue;
        }
        let ok_text = ast.types.span(*ok).get_text().trim().to_string();
        let ret_span = ast.types.span(ret).clone();
        let edit = match ok_text.is_empty() || matches!(ast.types[*ok], TypeExpr::Unit) {
            // `-> !` is `-> ()!`: it then gives nothing, said by no `->` at all.
            true => {
                let text = ret_span.source.content();
                let before = text[..ret_span.start_offset].trim_end();
                let Some(arrow) = before.strip_suffix("->") else {
                    continue;
                };
                let start = arrow.trim_end().len();
                (
                    Span::from_range(start..end(&ret_span), ret_span.source.clone()),
                    String::new(),
                )
            }
            false => (ret_span.clone(), ok_text.clone()),
        };
        let instead = if ok_text.is_empty() {
            "()".to_string()
        } else {
            ok_text
        };
        let fix = caller_edits(tree, f, |g| gives(tree, g, Some(LangStruct::Outcome))).map(
            |mut edits| {
                edits.push(edit);
                (format!("make it return `{instead}`"), edits)
            },
        );
        found.push(Hint {
            kind: HintKind::NeverFails,
            span: ret_span,
            name: func.name.name.to_string(),
            instead,
            fix,
        });
    }
}

/// Whether `e`, given by a function giving a `T?`, is never `none`.
fn has_value(tree: &Tree, e: Id<Expr>) -> bool {
    let (ast, typed) = (tree.ast, tree.typed);
    if typed.is_wrapped(e) || typed.never_returns(e) {
        return true;
    }
    match &ast.exprs[e] {
        Expr::Raise(_) | Expr::Impossible | Expr::Builtin => true,
        Expr::Block {
            value: Some(value), ..
        } => has_value(tree, *value),
        Expr::Block { stmts, value: None } => stmts.last().is_some_and(|&s| match &ast.stmts[s] {
            Stmt::Return(_) => true,
            Stmt::Expr(e) => typed.never_returns(*e) || matches!(ast.exprs[*e], Expr::Raise(_) | Expr::Impossible | Expr::Builtin),
            _ => false,
        }),
        Expr::Conditional {
            then, otherwise, ..
        } => has_value(tree, *then) && has_value(tree, *otherwise),
        Expr::Match { arms, .. } => arms.iter().all(|a| has_value(tree, a.body)),
        _ => false,
    }
}

/// `fn find() -> usize?` that never gives `none`.
fn never_none(tree: &Tree, values: &HashSet<Id<Func>>, found: &mut Vec<Hint>) {
    let (ast, typed) = (tree.ast, tree.typed);
    for (f, func) in ast.funcs.iter() {
        if !tree.changeable(f, values) {
            continue;
        }
        let (Some(ret), Some(body)) = (func.returns, func.body) else {
            continue;
        };
        let TypeExpr::Optional(inner) = &ast.types[ret] else {
            continue;
        };
        if !gives(tree, f, None) || matches!(ast.types[*inner], TypeExpr::Optional(_)) {
            continue;
        }
        let mut always = has_value(tree, body);
        for e in tree.exprs_of(f) {
            if !always {
                break;
            }
            if !typed.is_checked_expr(e) {
                always = false;
                continue;
            }
            // `x?` of an optional gives `none` on.
            if let Expr::Propagate(value) = ast.exprs[e]
                && tree.is_optional(typed.expr(value))
            {
                always = false;
            }
        }
        // Each `return`.
        let returns = (ast.stmts.iter())
            .filter(|(s, stmt)| {
                matches!(stmt, Stmt::Return(_)) && {
                    let mut at = Parent::Stmt(*s);
                    // In the function itself, not a closure in it.
                    loop {
                        match at {
                            Parent::Stmt(s) => match tree.stmt_parents.get(&s) {
                                Some(&p) => at = p,
                                None => break false,
                            },
                            Parent::Expr(e) => break tree.owners.get(&e) == Some(&(f, None)),
                        }
                    }
                }
            })
            .map(|(_, stmt)| match stmt {
                Stmt::Return(value) => *value,
                _ => None,
            })
            .collect::<Vec<_>>();
        for value in returns {
            always &= value.is_some_and(|v| has_value(tree, v));
        }
        if !always {
            continue;
        }
        let inner_text = ast.types.span(*inner).get_text().trim().to_string();
        let ret_span = ast.types.span(ret).clone();
        let fix = caller_edits(tree, f, |g| gives(tree, g, None)).map(|mut edits| {
            edits.push((ret_span.clone(), inner_text.clone()));
            (format!("make it return `{inner_text}`"), edits)
        });
        found.push(Hint {
            kind: HintKind::NeverNone,
            span: ret_span,
            name: func.name.name.to_string(),
            instead: inner_text,
            fix,
        });
    }
}

/// `fn total(xs: &mut List<i32>)` that only reads `xs`.
fn needless_mut_refs(tree: &Tree, values: &HashSet<Id<Func>>, found: &mut Vec<Hint>) {
    let (ast, names) = (tree.ast, tree.names);
    // Each parameter's uses.
    let mut uses: HashMap<DefId, Vec<Id<Expr>>> = HashMap::new();
    for (e, expr) in ast.exprs.iter() {
        if let Expr::Var(_) = expr
            && let Some(def) = names.expr(e)
            && matches!(names.def(def).kind, DefKind::Param { .. })
        {
            uses.entry(def).or_default().push(e);
        }
    }
    for (f, func) in ast.funcs.iter() {
        if !tree.changeable(f, values) || !func.effects.is_empty() {
            continue;
        }
        for (index, param) in func.params.iter().enumerate() {
            let Some(ty) = param.ty else { continue };
            // `_value`: said to be unused, as what it's for is its type.
            if param.out
                || param.mutable
                || param.name.name.starts_with('_')
                || func.from_params.iter().any(|&(_, p)| p == index)
            {
                continue;
            }
            let TypeExpr::Reference { mutable: true, .. } = ast.types[ty] else {
                continue;
            };
            let ty_span = ast.types.span(ty).clone();
            let text = ty_span.get_text();
            let Some(rest) = text.strip_prefix("&mut") else {
                continue;
            };
            if !rest.starts_with(char::is_whitespace) {
                continue;
            }
            let Some(&def) = names.params(f).get(index) else {
                continue;
            };
            // `@if LINUX { *p = … }`, which isn't resolved on other systems.
            if tree.unseen.names_in(&param.name.name, ast.funcs.span(f)) {
                continue;
            }
            let found_uses = uses.get(&def).map(Vec::as_slice).unwrap_or_default();
            let changed = found_uses.iter().any(|&u| {
                !tree.owners.contains_key(&u)
                    || !tree.typed.is_checked_expr(u)
                    || changes(tree, u, true)
            });
            if changed {
                continue;
            }
            // `&mut ` and the spaces after it, then `&mut x` at each call.
            let mut_len = text.len() - rest.trim_start().len();
            let mut edits = vec![(
                Span::from_range(
                    ty_span.start_offset..ty_span.start_offset + mut_len,
                    ty_span.source.clone(),
                ),
                "&".to_string(),
            )];
            let mut simple = true;
            let mut out = false;
            match tree.calls_of(f) {
                Some(calls) => {
                    for call in calls {
                        let arg = match &ast.exprs[call] {
                            Expr::Call { args, .. } => args.get(index).copied(),
                            Expr::MethodCall { args, .. } => {
                                index.checked_sub(1).and_then(|i| args.get(i).copied())
                            }
                            _ => None,
                        };
                        // `out value` is only given for a `&mut`.
                        if let Some(arg) = arg
                            && let Expr::Out(_) = ast.exprs[arg]
                        {
                            out = true;
                        }
                        if let Some(arg) = arg
                            && let Expr::Borrow { mutable: true, .. } = ast.exprs[arg]
                        {
                            let span = ast.exprs.span(arg);
                            let text = span.get_text();
                            match text.strip_prefix("&mut") {
                                Some(rest) if rest.starts_with(char::is_whitespace) => {
                                    let len = text.len() - rest.trim_start().len();
                                    edits.push((
                                        Span::from_range(
                                            span.start_offset..span.start_offset + len,
                                            span.source.clone(),
                                        ),
                                        "&".to_string(),
                                    ));
                                }
                                _ => simple = false,
                            }
                        }
                    }
                }
                None => simple = false,
            }
            if out {
                continue;
            }
            let instead = format!("&{}", rest.trim_start());
            found.push(Hint {
                kind: HintKind::NeedlessMutRef,
                span: ty_span,
                name: param.name.name.to_string(),
                fix: simple.then(|| ("lend it as `&`".to_string(), edits)),
                instead,
            });
        }
    }
}

/// Whether what's at `e`, a `&mut` parameter (`root`) or a place reached through it, may be
/// changed there or passed on to be.
fn changes(tree: &Tree, e: Id<Expr>, root: bool) -> bool {
    let (ast, typed) = (tree.ast, tree.typed);
    let Some(parent) = tree.parent(e) else {
        // A function's body gives it; a condition only reads it.
        let (f, _) = tree.owners[&e];
        return root && ast.funcs[f].body == Some(e);
    };
    let p = match parent {
        Parent::Stmt(s) => {
            return match &ast.stmts[s] {
                Stmt::For { .. } => match typed.for_loop(s) {
                    Some(Loop::Range) => false,
                    Some(Loop::Elements { take }) => take == Take::RefMut,
                    Some(Loop::Iterator { start, .. }) => start != Start::Iter,
                    None => true,
                },
                Stmt::Expr(_) | Stmt::If { .. } | Stmt::While { .. } => false,
                _ => root,
            };
        }
        Parent::Expr(p) => p,
    };
    match &ast.exprs[p] {
        Expr::Field { .. } | Expr::Deref(_) => changes(tree, p, false),
        Expr::Index { object, .. } if *object == e => changes(tree, p, false),
        Expr::Index { .. } => false,
        Expr::Propagate(_) => changes(tree, p, false),
        Expr::Assign { target, .. } => *target == e || root,
        Expr::Borrow { mutable, .. } => *mutable || (root && changes(tree, p, false)),
        Expr::MethodCall { receiver, .. } if *receiver == e => method_changes(tree, p, e),
        Expr::Call { .. } | Expr::MethodCall { .. } | Expr::CallValue { .. } => {
            root && !typed.is_downgraded(e)
        }
        Expr::Match { scrutinee, arms } if *scrutinee == e => {
            arms.iter().any(|a| binds_mut(tree, a.pattern))
        }
        Expr::Binary { .. }
        | Expr::Not(_)
        | Expr::Neg(_)
        | Expr::BitNot(_)
        | Expr::Cast { .. }
        | Expr::TryCast { .. }
        | Expr::Interpolated(_)
        | Expr::Range { .. }
        | Expr::Each(_) => false,
        Expr::Fallback { optional, .. } if *optional == e => false,
        _ => root,
    }
}

/// Whether method call `call` may change its receiver `receiver`.
fn method_changes(tree: &Tree, call: Id<Expr>, receiver: Id<Expr>) -> bool {
    use som_lang::BuiltinFunc;
    use som_typeck::ArrayMethod;
    let typed = tree.typed;
    if typed.field_call(call).is_some() {
        return false;
    }
    if let Some(method) = typed.array_method(call) {
        return matches!(
            method,
            ArrayMethod::GetMut | ArrayMethod::Set | ArrayMethod::SliceMut
        );
    }
    // What's there changes, though the pointer doesn't.
    if let Some(builtin) = typed.builtin_method(call, tree.names) {
        return matches!(
            builtin,
            BuiltinFunc::PointerTake
                | BuiltinFunc::PointerPut
                | BuiltinFunc::PointerAtMut
                | BuiltinFunc::PointerFree
                | BuiltinFunc::CountRetain
                | BuiltinFunc::CountRelease
        );
    }
    if typed.is_auto_iter(receiver) {
        return false;
    }
    let Some(f) = tree.func_of(typed.method(call)) else {
        return true;
    };
    let params = &typed.func(f).params;
    match params.first().map(|&p| typed.ty(p)) {
        Some(Ty::Ref { mutable, .. }) => *mutable,
        // Taken as it is: copied out of what it's lent through.
        Some(_) => false,
        None => true,
    }
}

/// Whether `pattern`, or one inside it, binds what it matches as `&mut`.
fn binds_mut(tree: &Tree, pattern: Id<Pattern>) -> bool {
    if (tree.typed.pattern(pattern)).is_some_and(|info| info.by_ref == Some(true)) {
        return true;
    }
    match &tree.ast.patterns[pattern] {
        Pattern::Failed(inner) => binds_mut(tree, *inner),
        Pattern::Variant { fields, .. } => match fields {
            PatternFields::Unit => false,
            PatternFields::Tuple(inner) => inner.iter().any(|&p| binds_mut(tree, p)),
            PatternFields::Named { fields, .. } => fields.iter().any(|&(_, p)| binds_mut(tree, p)),
        },
        _ => false,
    }
}

/// `any Speak` that only `Dog`s are ever made into: not of the standard library's traits,
/// which its own code makes too.
fn one_any_type(tree: &Tree, found: &mut Vec<Hint>) {
    let (ast, names, typed) = (tree.ast, tree.names, tree.typed);
    // Each trait, and the types made an `any` of it; `None` where one isn't known here.
    let mut made: HashMap<DefId, Option<HashSet<TypeId>>> = HashMap::new();
    for (e, _) in ast.exprs.iter() {
        if !mine(ast, e) {
            continue;
        }
        let Some(any) = typed.made_any(e) else {
            continue;
        };
        let Ty::Any(trait_, _) = typed.ty(any) else {
            continue;
        };
        let ty = typed.expr(e);
        let entry = made.entry(*trait_).or_insert_with(|| Some(HashSet::new()));
        match concrete(typed, ty) {
            true => {
                if let Some(types) = entry {
                    types.insert(ty);
                }
            }
            false => *entry = None,
        }
    }
    for (t, ty) in ast.types.iter() {
        let TypeExpr::Any { args, .. } = ty else {
            continue;
        };
        if !mine(ast, t) || !args.is_empty() {
            continue;
        }
        let Some(trait_) = names.ty(t) else { continue };
        if tree.is_std(trait_) || !matches!(names.def(trait_).kind, DefKind::Trait(_)) {
            continue;
        }
        let Some(Some(types)) = made.get(&trait_) else {
            continue;
        };
        let [only] = types.iter().collect::<Vec<_>>()[..] else {
            continue;
        };
        let span = ast.types.span(t).clone();
        found.push(Hint {
            kind: HintKind::OneAnyType,
            name: span.get_text().to_string(),
            instead: typed.display(*only, names),
            span,
            fix: None,
        });
    }
}

/// Whether `ty` is a type of its own, not a parameter standing for others.
fn concrete(typed: &Typed, ty: TypeId) -> bool {
    match typed.ty(ty) {
        Ty::Param(_) | Ty::Assoc { .. } | Ty::Var(_) | Ty::Error | Ty::Any(..) => false,
        t => t.children().into_iter().all(|c| concrete(typed, c)),
    }
}

/// Whether method call `e` calls the standard library's iterator method `name`, with `args`
/// arguments.
fn std_method(tree: &Tree, e: Id<Expr>, name: &str, args: usize) -> bool {
    let Expr::MethodCall {
        method,
        args: given,
        ..
    } = &tree.ast.exprs[e]
    else {
        return false;
    };
    *method.name == *name
        && given.len() == args
        && tree.typed.method(e).is_some_and(|def| tree.is_std(def))
}

/// `xs.where(p).first()` → `xs.first(p)`, `xs.nth(0)` → `xs.first()`.
fn iterator_shortcuts(tree: &Tree, found: &mut Vec<Hint>) {
    let ast = tree.ast;
    for (e, expr) in ast.exprs.iter() {
        if !tree.owners.contains_key(&e) || !tree.typed.is_checked_expr(e) {
            continue;
        }
        let Expr::MethodCall {
            receiver,
            method,
            args,
        } = expr
        else {
            continue;
        };
        let span = ast.exprs.span(e).clone();
        if std_method(tree, e, "first", 0) && std_method(tree, *receiver, "where", 1) {
            let Expr::MethodCall {
                receiver: _,
                method: where_,
                args: predicate,
            } = &ast.exprs[*receiver]
            else {
                continue;
            };
            // From `where` to the end: `where(p).first()` becomes `first(p)`.
            let from = where_.span.start_offset;
            if where_.span.source.identifier() != span.source.identifier() || from > end(&span) {
                continue;
            }
            let replaced = Span::from_range(from..end(&span), span.source.clone());
            let instead = format!("first({})", ast.exprs.span(predicate[0]).get_text());
            found.push(Hint {
                kind: HintKind::IteratorShortcut,
                span: replaced.clone(),
                name: replaced.get_text().to_string(),
                fix: Some((
                    format!("write `{instead}`"),
                    vec![(replaced, instead.clone())],
                )),
                instead,
            });
        } else if std_method(tree, e, "nth", 1) && matches!(ast.exprs[args[0]], Expr::Int(0)) {
            let from = method.span.start_offset;
            if method.span.source.identifier() != span.source.identifier() || from > end(&span) {
                continue;
            }
            let replaced = Span::from_range(from..end(&span), span.source.clone());
            let instead = "first()".to_string();
            found.push(Hint {
                kind: HintKind::IteratorShortcut,
                span: replaced.clone(),
                name: replaced.get_text().to_string(),
                fix: Some((
                    format!("write `{instead}`"),
                    vec![(replaced, instead.clone())],
                )),
                instead,
            });
        }
    }
}

/// `for x in xs.with_index()` that only reads `x.value`: `for x in &xs`, and `x`.
fn needless_indexes(tree: &Tree, found: &mut Vec<Hint>) {
    let (ast, names, typed) = (tree.ast, tree.names, tree.typed);
    // Each loop variable's uses.
    let mut uses: HashMap<DefId, Vec<Id<Expr>>> = HashMap::new();
    for (e, expr) in ast.exprs.iter() {
        if let Expr::Var(_) = expr
            && let Some(def) = names.expr(e)
        {
            uses.entry(def).or_default().push(e);
        }
    }
    for (s, stmt) in ast.stmts.iter() {
        let Stmt::For {
            name,
            mutable: false,
            iterable,
            ..
        } = stmt
        else {
            continue;
        };
        if !mine(ast, s)
            || !tree.owners.contains_key(iterable)
            || !std_method(tree, *iterable, "with_index", 0)
        {
            continue;
        }
        let Expr::MethodCall { receiver, .. } = &ast.exprs[*iterable] else {
            continue;
        };
        let Some(def) = names.local(s) else { continue };
        if tree.unseen.names_in(&name.name, ast.stmts.span(s)) {
            continue;
        }
        let mut edits = Vec::new();
        let mut plain = true;
        for &u in uses.get(&def).map(Vec::as_slice).unwrap_or_default() {
            let field = match tree.parent(u) {
                Some(Parent::Expr(p)) => match &ast.exprs[p] {
                    Expr::Field { field, .. } if *field.name == *"value" => Some(p),
                    _ => None,
                },
                _ => None,
            };
            let Some(field) = field else {
                plain = false;
                break;
            };
            // `x.value = …` or `&mut x.value` would change the loop's own copy.
            let changed = match tree.parent(field) {
                Some(Parent::Expr(p)) => match &ast.exprs[p] {
                    Expr::Assign { target, .. } => *target == field,
                    Expr::Borrow { mutable, .. } => *mutable,
                    _ => false,
                },
                _ => false,
            };
            if changed || !tree.own(ast.exprs.span(field)) {
                plain = false;
                break;
            }
            edits.push((ast.exprs.span(field).clone(), name.name.to_string()));
        }
        if !plain {
            continue;
        }
        // What it went over: borrowed, as `with_index` lends it to its `iter`, unless it's an
        // iterator already or lent already.
        let receiver_span = ast.exprs.span(*receiver);
        let receiver_text = receiver_span.get_text().to_string();
        let place = {
            let mut at = *receiver;
            loop {
                match &ast.exprs[at] {
                    Expr::Var(_) => break true,
                    Expr::Field { object, .. } => at = *object,
                    _ => break false,
                }
            }
        };
        let over = match (
            typed.is_auto_iter(*receiver),
            typed.ty(typed.expr(*receiver)),
        ) {
            (false, _) | (true, Ty::Ref { mutable: false, .. }) => Some(receiver_text),
            (true, Ty::Ref { .. }) => None,
            (true, _) if place && !receiver_text.starts_with('.') => {
                Some(format!("&{receiver_text}"))
            }
            (true, _) => None,
        };
        let iterable_span = ast.exprs.span(*iterable).clone();
        let fix = over.map(|over| {
            edits.push((iterable_span.clone(), over));
            ("leave out the index".to_string(), edits)
        });
        found.push(Hint {
            kind: HintKind::NeedlessIndex,
            span: iterable_span,
            name: name.name.to_string(),
            instead: String::new(),
            fix,
        });
    }
}

/// What `e` always is, if it's a `bool` known while compiling from literals and constants.
fn truth(tree: &Tree, e: Id<Expr>) -> Option<bool> {
    let (ast, names, typed) = (tree.ast, tree.names, tree.typed);
    let number = |e: Id<Expr>| typed.const_number(ast, names, e);
    match &ast.exprs[e] {
        Expr::Bool(b) => Some(*b),
        Expr::Not(inner) => truth(tree, *inner).map(|b| !b),
        Expr::Var(_) => match names.def(names.expr(e)?).kind {
            DefKind::Const(c) => match typed.const_value(c)? {
                som_typeck::ConstValue::Bool(b) => Some(b),
                _ => None,
            },
            _ => None,
        },
        Expr::Binary { op, lhs, rhs } => match op {
            BinOp::And => Some(truth(tree, *lhs)? && truth(tree, *rhs)?),
            BinOp::Or => Some(truth(tree, *lhs)? || truth(tree, *rhs)?),
            BinOp::Equals
            | BinOp::NotEquals
            | BinOp::LessThan
            | BinOp::GreaterThan
            | BinOp::LessThanOrEqual
            | BinOp::GreaterThanOrEqual => {
                let (a, b) = match (number(*lhs), number(*rhs)) {
                    (Some(a), Some(b)) => (a, b),
                    _ => {
                        let (a, b) = (truth(tree, *lhs)?, truth(tree, *rhs)?);
                        return match op {
                            BinOp::Equals => Some(a == b),
                            BinOp::NotEquals => Some(a != b),
                            _ => None,
                        };
                    }
                };
                Some(match op {
                    BinOp::Equals => a == b,
                    BinOp::NotEquals => a != b,
                    BinOp::LessThan => a < b,
                    BinOp::GreaterThan => a > b,
                    BinOp::LessThanOrEqual => a <= b,
                    _ => a >= b,
                })
            }
            _ => None,
        },
        _ => None,
    }
}

/// `assert(SIZE > 0)` as a statement, where it always holds: `@assert(SIZE > 0)`. Not in a
/// test, which checks what it asserts as the program runs.
fn const_asserts(tree: &Tree, found: &mut Vec<Hint>) {
    let ast = tree.ast;
    for (e, expr) in ast.exprs.iter() {
        let Expr::Call { callee, args, .. } = expr else {
            continue;
        };
        let Some(&(f, None)) = tree.owners.get(&e) else {
            continue;
        };
        if ast.funcs[f].test
            || *callee.name().name != *"assert"
            || callee.segments.len() != 1
            || args.is_empty()
            || args.len() > 2
            || !matches!(tree.parent(e), Some(Parent::Stmt(s)) if matches!(ast.stmts[s], Stmt::Expr(_)))
        {
            continue;
        }
        let Some(def) = tree.typed.callee(e, tree.names) else {
            continue;
        };
        if !tree.is_std(def) || truth(tree, args[0]) != Some(true) {
            continue;
        }
        let span = ast.exprs.span(e).clone();
        let instead = format!("@{}", span.get_text());
        found.push(Hint {
            kind: HintKind::ConstAssert,
            name: span.get_text().to_string(),
            fix: Some((
                format!("write `{instead}`"),
                vec![(
                    Span::from_range(span.start_offset..span.start_offset, span.source.clone()),
                    "@".to_string(),
                )],
            )),
            instead,
            span,
        });
    }
}

/// Whether `module` sees `def` by its name.
fn sees(scopes: &Scopes, module: som_ast::ModuleId, def: DefId) -> bool {
    scopes.items(module).contains(&def)
        || (scopes.visible(module, &[]).iter()).any(|&m| scopes.items(m).contains(&def))
}

/// `rgb(1.0, 1.0, 1.0)` or `Vec4 { x: 0.0, … }` where a constant of the type it makes, declared
/// in its `impl`, has the same value: `Color::WHITE`. Only for structs, made by a literal or by
/// a call that does nothing outside the program, each worked out while compiling.
pub(crate) fn named_constants(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    scopes: &Scopes,
    unseen: &Unseen,
    base: Option<&som_mir::Mir>,
) -> Vec<Hint> {
    let tree = Tree::new(ast, names, typed, unseen);
    // The constants of each type, declared in an impl block for it alone.
    let plain_impl = |c: Id<som_ast::Const>| {
        (ast.modules.iter().flat_map(|m| &m.items)).any(|item| {
            matches!(item, som_ast::Item::Impl(i)
                if i.consts.contains(&c) && i.generics.is_empty() && i.trait_.is_none())
        })
    };
    let mut consts: HashMap<TypeId, Vec<Id<som_ast::Const>>> = HashMap::new();
    for (c, konst) in ast.consts.iter() {
        let Some(owner) = names.const_owner(c) else {
            continue;
        };
        let plain_type = match names.def(owner).kind {
            DefKind::Struct(s) => !ast.structs[s].is_enum() && ast.structs[s].generics.is_empty(),
            DefKind::Distinct { .. } => true,
            _ => false,
        };
        if !plain_type || !konst.is_named() || konst.in_place || !plain_impl(c) {
            continue;
        }
        let ty = typed.expr(konst.value);
        if matches!(typed.ty(ty), Ty::Struct(..)) {
            consts.entry(ty).or_default().push(c);
        }
    }
    if consts.is_empty() {
        return Vec::new();
    }
    // What's written out that could be one: a literal, or a call of literals.
    let mut candidates = Vec::new();
    for &e in tree.owners.keys() {
        if !typed.is_checked_expr(e) || !consts.contains_key(&typed.expr(e)) {
            continue;
        }
        let candidate = match &ast.exprs[e] {
            Expr::Construct { base: None, .. } => literal(ast, e),
            Expr::Call { args, .. } => {
                // Written out: a call given no values, `Color::dark()`, names its own.
                !args.is_empty()
                    && args.iter().all(|&a| number(ast, a).is_some())
                    && tree.called(e).is_some()
            }
            _ => false,
        };
        if candidate && tree.own(ast.exprs.span(e)) {
            candidates.push(e);
        }
    }
    if candidates.is_empty() {
        return Vec::new();
    }
    // The constants' values, worked out as the program would.
    let wanted: Vec<Id<som_ast::Const>> = (candidates.iter())
        .flat_map(|&e| consts[&typed.expr(e)].iter().copied())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let (mir, inits) = som_lower::lower_inits(ast, names, typed, &wanted, base);
    let (values, _) = som_comptime::evaluate(&mir, &inits);
    let value_of: HashMap<Id<som_ast::Const>, som_mir::ConstKind> = (wanted.iter().copied())
        .zip(values)
        .filter_map(|(c, v)| Some((c, v?)))
        .collect();
    let mut lowered: HashMap<Id<Func>, Option<(som_mir::Mir, som_mir::FuncId)>> = HashMap::new();
    let mut found = Vec::new();
    for e in candidates {
        let span = ast.exprs.span(e).clone();
        let value = match &ast.exprs[e] {
            Expr::Call { args, .. } => {
                let Some(g) = tree.called(e) else { continue };
                let entry = lowered
                    .entry(g)
                    .or_insert_with(|| pure_call(ast, names, typed, g, base));
                let Some((mir, id)) = entry else { continue };
                let params = &mir.funcs[*id].params;
                if params.len() != args.len() {
                    continue;
                }
                let given: Vec<som_mir::Const> = (args.iter().zip(params))
                    .filter_map(|(&a, &ty)| {
                        Some(som_mir::Const {
                            kind: number(ast, a)?.as_number_of(&mir.types, ty),
                            ty,
                        })
                    })
                    .collect();
                let (value, errors) = som_comptime::call(mir, *id, &given, &span.get_text(), &span);
                match value {
                    Some(value) if errors.is_empty() => Some(value),
                    _ => continue,
                }
            }
            _ => None,
        };
        let same = |c: &Id<som_ast::Const>| {
            value_of.get(c).is_some_and(|known| match &value {
                Some(value) => same_value(value, known),
                None => matches_literal(ast, names, typed, e, known),
            })
        };
        let Some(&c) = consts[&typed.expr(e)].iter().find(|c| same(c)) else {
            continue;
        };
        // Named as `Type::NAME`, where both can be seen.
        let (f, _) = tree.owners[&e];
        let module = names.def(names.func(f)).module;
        let owner = names.const_owner(c).expect("a type's constant");
        let viewer = som_resolve::visibility::Viewer {
            module: Some(module),
            file: span.source.identifier(),
            owner: None,
        };
        let seen = som_resolve::visibility::can_see(ast, names, names.const_def(c), viewer)
            && (names.def(owner).module == module || sees(scopes, module, owner));
        if !seen {
            continue;
        }
        let instead = format!("{}::{}", names.def(owner).name, ast.consts[c].name.name);
        found.push(Hint {
            kind: HintKind::NamedConstant,
            name: span.get_text().to_string(),
            fix: Some((
                format!("write `{instead}`"),
                vec![(span.clone(), instead.clone())],
            )),
            instead,
            span,
        });
    }
    found.sort_by_key(|h| key(&h.span));
    found
}

/// What calling `g` while compiling needs, if it does nothing outside the program: it calls
/// no function without a body but the ones that stop it.
fn pure_call(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    g: Id<Func>,
    base: Option<&som_mir::Mir>,
) -> Option<(som_mir::Mir, som_mir::FuncId)> {
    let func = &ast.funcs[g];
    if func.body.is_none() || !names.type_params(g).is_empty() {
        return None;
    }
    let (mir, id) = som_lower::lower_call(ast, names, typed, g, base);
    let pure = (mir.funcs.iter_with_ids()).all(|(f, function)| {
        function.body.is_some()
            || Some(f) == mir.fail
            || Some(f) == mir.overflowed
            || mir.measures.contains_key(&f)
    });
    pure.then_some((mir, id))
}

/// The number or `bool` `e` is written as.
fn number(ast: &Ast, e: Id<Expr>) -> Option<som_mir::ConstKind> {
    use som_mir::ConstKind;
    match &ast.exprs[e] {
        Expr::Int(n) => Some(ConstKind::Int(*n)),
        Expr::Char(c) => Some(ConstKind::Int(*c as i128)),
        Expr::Float(x) => Some(ConstKind::Float(*x)),
        Expr::Bool(b) => Some(ConstKind::Bool(*b)),
        Expr::Neg(inner) => match number(ast, *inner)? {
            ConstKind::Int(n) => Some(ConstKind::Int(-n)),
            ConstKind::Float(x) => Some(ConstKind::Float(-x)),
            _ => None,
        },
        _ => None,
    }
}

/// Whether `e` is written out of numbers alone: a struct literal of them, or an array.
fn literal(ast: &Ast, e: Id<Expr>) -> bool {
    match &ast.exprs[e] {
        Expr::Construct {
            fields, base: None, ..
        } => fields.iter().all(|&(_, v)| literal(ast, v)),
        Expr::Array(items) => items.iter().all(|&v| literal(ast, v)),
        _ => number(ast, e).is_some(),
    }
}

/// Whether two values worked out while compiling are the same.
fn same_value(a: &som_mir::ConstKind, b: &som_mir::ConstKind) -> bool {
    use som_mir::ConstKind;
    match (a, b) {
        (ConstKind::Zeroed, other) | (other, ConstKind::Zeroed) => is_zero(other),
        (ConstKind::Int(x), ConstKind::Int(y)) => x == y,
        (ConstKind::Float(x), ConstKind::Float(y)) => x == y,
        (ConstKind::Bool(x), ConstKind::Bool(y)) => x == y,
        (ConstKind::Aggregate(xs), ConstKind::Aggregate(ys)) => {
            xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| same_value(&x.kind, &y.kind))
        }
        _ => false,
    }
}

fn is_zero(value: &som_mir::ConstKind) -> bool {
    use som_mir::ConstKind;
    match value {
        ConstKind::Zeroed => true,
        ConstKind::Int(n) => *n == 0,
        ConstKind::Float(x) => *x == 0.0 && x.is_sign_positive(),
        ConstKind::Bool(b) => !b,
        ConstKind::Aggregate(parts) => parts.iter().all(|p| is_zero(&p.kind)),
        _ => false,
    }
}

/// Whether literal `e` has value `value`: its fields in the order its struct declares them.
fn matches_literal(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    e: Id<Expr>,
    value: &som_mir::ConstKind,
) -> bool {
    use som_mir::ConstKind;
    if let ConstKind::Zeroed = value {
        return zero_literal(ast, e);
    }
    match (&ast.exprs[e], value) {
        (Expr::Construct { fields, .. }, ConstKind::Aggregate(parts)) => {
            let Ty::Struct(def, _) = typed.ty(typed.expr(e)) else {
                return false;
            };
            let DefKind::Struct(s) = names.def(*def).kind else {
                return false;
            };
            let declared = &ast.structs[s].fields;
            declared.len() == parts.len()
                && fields.len() == declared.len()
                && declared.iter().zip(parts).all(|(field, part)| {
                    (fields.iter().find(|(name, _)| name.name == field.name.name))
                        .is_some_and(|&(_, v)| matches_literal(ast, names, typed, v, &part.kind))
                })
        }
        (Expr::Array(items), ConstKind::Aggregate(parts)) => {
            items.len() == parts.len()
                && (items.iter().zip(parts))
                    .all(|(&v, part)| matches_literal(ast, names, typed, v, &part.kind))
        }
        _ => {
            let Some(written) = number(ast, e) else {
                return false;
            };
            let f32_ = matches!(typed.ty(typed.expr(e)), Ty::Float(som_ast::FloatTy::F32));
            match (written, value) {
                (ConstKind::Int(n), ConstKind::Int(m)) => n == *m,
                (ConstKind::Int(n), ConstKind::Float(x)) => n as f64 == *x,
                (ConstKind::Float(a), ConstKind::Float(b)) if f32_ => a as f32 == *b as f32,
                (ConstKind::Float(a), ConstKind::Float(b)) => a == *b,
                (ConstKind::Bool(a), ConstKind::Bool(b)) => a == *b,
                _ => false,
            }
        }
    }
}

fn zero_literal(ast: &Ast, e: Id<Expr>) -> bool {
    match &ast.exprs[e] {
        Expr::Construct { fields, .. } => fields.iter().all(|&(_, v)| zero_literal(ast, v)),
        Expr::Array(items) => items.iter().all(|&v| zero_literal(ast, v)),
        _ => number(ast, e).is_some_and(|n| is_zero(&n)),
    }
}
