//! Code that does nothing, in the program's own files: variables nothing reads, a `mut` on
//! one nothing changes, `use`s nothing is named through, private items nothing names, code
//! after a jump, an `else` after a branch that always leaves, and `== true`. An editor shows
//! each faded; compiling says nothing of them.

use std::collections::{HashMap, HashSet};

use som_ast::{Ast, BinOp, Child, Expr, Id, Pattern, Span, Stmt, Visibility};
use som_base::message::code;
use som_base::{Diagnostic, Fix, Label, msg};
use som_resolve::{DefId, DefKind, Names};
use som_typeck::Typed;

use crate::unseen::{Unseen, function_around};

#[derive(Clone, Debug)]
pub struct Unused {
    pub kind: UnusedKind,
    /// What's shown faded.
    pub faded: Vec<Span>,
    /// The name it's about, or what it reads as, for the message.
    pub name: String,
    /// What it's replaced with to leave it out, if anything can be.
    pub fix: Option<(String, Vec<(Span, String)>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnusedKind {
    /// `let total = 0` that nothing reads.
    UnusedVariable,
    /// The `mut ` of a variable nothing changes.
    NeedlessMut,
    /// `use som::io` that nothing is named through.
    UnusedImport,
    /// A private function, method, struct, enum, variant or constant that nothing names.
    UnusedFunction,
    UnusedMethod,
    UnusedStruct,
    UnusedEnum,
    UnusedVariant,
    UnusedConstant,
    /// What's after a `return`, `break`, `continue` or `panic`.
    Unreachable,
    /// `else` after a branch that always leaves.
    NeedlessElse,
    /// `== true`, `!= false`.
    NeedlessComparison,
    /// `x = 1` that `x = 2` overwrites before anything reads `x`.
    DeadStore,
    /// The value of `let mut x = 0` that `x = 2` overwrites before anything reads `x`.
    DeadStart,
}

impl UnusedKind {
    /// Whether the code very likely doesn't do what was meant, a warning: what's after a
    /// `return`, a value stored for nothing. The rest is only not needed, a hint.
    pub fn is_likely_mistake(self) -> bool {
        matches!(self, UnusedKind::Unreachable | UnusedKind::DeadStore)
    }
}

impl Unused {
    pub fn to_diagnostic(&self) -> Diagnostic {
        let at = self.faded[0].clone();
        let name = code(self.name.clone());
        let (message, label) = match self.kind {
            UnusedKind::UnusedVariable => (msg![name, " is never used"], "nothing reads it"),
            UnusedKind::NeedlessMut => (
                msg!["the ", code("mut"), " of ", name, " isn't needed"],
                "nothing changes it",
            ),
            UnusedKind::UnusedImport => (msg![name, " is never used"], "nothing is named through it"),
            UnusedKind::UnusedFunction => (
                msg!["function ", name, " is never used"],
                "nothing calls it",
            ),
            UnusedKind::UnusedMethod => {
                (msg!["method ", name, " is never used"], "nothing calls it")
            }
            UnusedKind::UnusedStruct => {
                (msg!["struct ", name, " is never used"], "nothing names it")
            }
            UnusedKind::UnusedEnum => (msg!["enum ", name, " is never used"], "nothing names it"),
            UnusedKind::UnusedVariant => {
                (msg!["variant ", name, " is never used"], "nothing names it")
            }
            UnusedKind::UnusedConstant => (
                msg!["constant ", name, " is never used"],
                "nothing names it",
            ),
            UnusedKind::Unreachable => (
                msg!["this code is never reached"],
                "what's before it always leaves",
            ),
            UnusedKind::NeedlessElse => (
                msg!["this ", code("else"), " isn't needed"],
                "the branch before it always leaves",
            ),
            UnusedKind::NeedlessComparison => (
                msg!["comparing with ", name, " isn't needed"],
                "it's already a `bool`",
            ),
            UnusedKind::DeadStore => (
                msg!["the value stored in ", name, " is never used"],
                "it's overwritten before anything reads it",
            ),
            UnusedKind::DeadStart => (
                msg!["the value ", name, " starts with is never used"],
                "it's overwritten before anything reads it",
            ),
        };
        let diagnostic = match self.kind.is_likely_mistake() {
            true => Diagnostic::warning(message),
            false => Diagnostic::hint(message),
        };
        let mut diagnostic = diagnostic.with_label(Label::primary(at, label));
        if let Some((title, edits)) = &self.fix {
            diagnostic = diagnostic.with_fix(Fix {
                title: msg![title.clone()],
                edits: edits.clone(),
            });
        }
        diagnostic
    }
}

/// Everything in the program's own code that does nothing, in the order it's written.
/// Not what a branch left unchecked names: on another system, that branch may use it.
pub(crate) fn find(ast: &Ast, names: &Names, typed: &Typed, unseen: &Unseen) -> Vec<Unused> {
    let used = used_defs(ast, names, typed);
    let mut found = Vec::new();
    variables(ast, names, typed, &used, unseen, &mut found);
    items(ast, names, &used, unseen, &mut found);
    imports(ast, names, unseen, &mut found);
    jumps(ast, typed, &mut found);
    comparisons(ast, names, typed, &mut found);
    dead_stores(ast, names, typed, unseen, &mut found);
    // Not in the copies of a library's code made for the program's types.
    let files: HashSet<&str> = (ast.modules.iter_with_ids())
        .filter(|(m, _)| mine(ast, *m))
        .flat_map(|(_, module)| module.files.iter().map(|f| f.identifier()))
        .collect();
    found.retain(|u| {
        (u.faded.iter()).all(|s| s.length > 0 && files.contains(s.source.identifier()))
    });
    let mut seen = HashSet::new();
    found.retain(|u| seen.insert((u.kind, key(&u.faded[0]))));
    found.sort_by_key(|u| key(&u.faded[0]));
    found
}

fn key(span: &Span) -> (String, usize) {
    (span.source.identifier().to_string(), span.start_offset)
}

fn mine<T>(ast: &Ast, id: Id<T>) -> bool {
    id.unit() == ast.unit
}

/// Every definition something names: by a path, a method call, a type, or a pattern. A
/// method's type, and a variant's enum, count as named with it. Only the program's code is looked
/// at: what it was checked after can't name what's its own.
fn used_defs(ast: &Ast, names: &Names, typed: &Typed) -> HashSet<DefId> {
    let mut used = HashSet::new();
    for (id, expr) in ast.exprs.of_unit(ast.unit) {
        used.extend(names.expr(id));
        used.extend(typed.method(id));
        if let Expr::Call { .. } = expr {
            used.extend(typed.callee(id, names));
        }
    }
    for (id, _) in ast.types.of_unit(ast.unit) {
        used.extend(names.ty(id));
    }
    for (id, _) in ast.stmts.of_unit(ast.unit) {
        used.extend(names.loop_target(id));
    }
    for (id, pattern) in ast.patterns.of_unit(ast.unit) {
        // The `match` an enum's `Cast` is made of, which gives each variant its value.
        if let Some(def) = names.pattern(id)
            && matches!(pattern, Pattern::Variant { .. })
            && key(&names.def(def).span) == key(ast.patterns.span(id))
        {
            continue;
        }
        if !matches!(pattern, Pattern::Binding { .. }) {
            used.extend(names.pattern(id));
        }
        if let Some(info) = typed.pattern(id)
            && let (Some(s), Some(v)) = (info.strukt, info.variant)
        {
            used.extend(names.variants(s).get(v).copied());
        }
    }
    let owners: Vec<DefId> = (used.iter())
        .filter_map(|&def| match names.def(def).kind {
            DefKind::Func(f) => names.impl_of(f).and_then(|i| names.impls[i].owner),
            DefKind::Variant { strukt, .. } => Some(names.strukt(strukt)),
            DefKind::Const(c) => names.const_owner(c),
            _ => None,
        })
        .collect();
    used.extend(owners);
    used
}

/// A variable, with every copy of it an `@for` made.
struct Variable {
    name: Span,
    used: bool,
    mutable: bool,
    changed: bool,
}

fn variables(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    used: &HashSet<DefId>,
    unseen: &Unseen,
    found: &mut Vec<Unused>,
) {
    // What changes a variable in code checked once per instance, an `@if` or `@for` over a
    // generic `T`, is only known while lowering: their `mut`s are left alone.
    let per_instance: Vec<&Span> = (ast.funcs.iter())
        .filter(|&(f, _)| mine(ast, f) && typed.is_per_instance(f))
        .map(|(f, _)| ast.funcs.span(f))
        .collect();
    let inside = |at: &Span| {
        per_instance.iter().any(|f| {
            f.source.identifier() == at.source.identifier()
                && (f.start_offset..f.start_offset + f.length).contains(&at.start_offset)
        })
    };
    // `A { a }`: the field and the binding are named once, so it's left out as `a: _`.
    let shorthand: HashSet<(String, usize)> = (ast.patterns.iter())
        .filter_map(|(_, p)| match p {
            Pattern::Variant {
                fields: som_ast::PatternFields::Named { fields, .. },
                ..
            } => Some(fields),
            _ => None,
        })
        .flatten()
        .filter(|(name, sub)| ast.patterns.span(*sub).start_offset == name.span.start_offset)
        .map(|(name, _)| key(&name.span))
        .collect();
    // The types parts name, `test::count`: a parameter's, if it's one of a function's.
    let part_types: HashSet<_> = (names.defs.iter_with_ids())
        .filter(|&(def, _)| names.part_owner(def).is_some())
        .filter_map(|(_, d)| match d.kind {
            DefKind::Alias { ty } => Some(ty),
            _ => None,
        })
        .collect();
    let mut by_span: HashMap<(String, usize), Variable> = HashMap::new();
    for (def, d) in names.defs.iter_with_ids() {
        let mutable = match d.kind {
            DefKind::Local(stmt) if mine(ast, stmt) => match &ast.stmts[stmt] {
                Stmt::Let { mutable, .. } | Stmt::For { mutable, .. } => *mutable,
                _ => continue,
            },
            // `@for v in T { v => … }`: each copy's `v` is a variant's name the compiler
            // wrote there, not a name to rename.
            DefKind::Binding(_) if *d.span.get_text() != *d.name => continue,
            DefKind::Binding(p) if mine(ast, p) => {
                matches!(ast.patterns[p], Pattern::Binding { mutable: true, .. })
            }
            DefKind::ClosureParam { closure, .. } if mine(ast, closure) => false,
            DefKind::Param { func, index } if mine(ast, func) => {
                let f = &ast.funcs[func];
                // A trait's implementation takes what the trait says, used or not.
                let in_trait_impl = names
                    .impl_of(func)
                    .is_some_and(|i| names.impls[i].trait_.is_some());
                // The compiler uses those of a `@builtin` function.
                let builtin = names.builtin(names.func(func)).is_some();
                if f.body.is_none() || f.in_trait || in_trait_impl || builtin {
                    continue;
                }
                // `fn embed(path: string) -> [u8; @file_size(path)]`: its types name it too.
                if f.from_params.iter().any(|&(_, p)| p == index) {
                    continue;
                }
                // Named elsewhere by its name: `@contract kernel(i) => …`, or as a type,
                // `Window::open::scale`. Renamed, those would name nothing.
                let in_contract = (names.call_facts(func).iter()).any(|&(p, _)| p == Some(index));
                if in_contract
                    || f.params[index]
                        .ty
                        .is_some_and(|ty| part_types.contains(&ty))
                {
                    continue;
                }
                let param = &f.params[index];
                param.mutable && !param.out
            }
            _ => continue,
        };
        if d.name.starts_with('_') || &*d.name == "self" || d.span.length == 0 {
            continue;
        }
        let entry = by_span.entry(key(&d.span)).or_insert(Variable {
            name: d.span.clone(),
            used: false,
            mutable,
            changed: false,
        });
        entry.used |= used.contains(&def);
        entry.changed |= typed.changed(def);
    }
    for variable in by_span.into_values() {
        let name = variable.name.get_text().to_string();
        // Read or changed in a branch for another system: `@if MACOS { flags = … }`.
        let scope = function_around(ast, &variable.name).unwrap_or_else(|| variable.name.clone());
        if unseen.names_in(&name, &scope) {
            continue;
        }
        if !variable.used {
            let fix = match shorthand.contains(&key(&variable.name)) {
                true => (format!("write `{name}: _`"), format!("{name}: _")),
                false => (format!("rename it `_{name}`"), format!("_{name}")),
            };
            found.push(Unused {
                kind: UnusedKind::UnusedVariable,
                faded: vec![variable.name.clone()],
                fix: Some((fix.0, vec![(variable.name.clone(), fix.1)])),
                name,
            });
        } else if variable.mutable
            && !variable.changed
            && !inside(&variable.name)
            && let Some(mutable) = keyword_before(&variable.name, "mut")
        {
            found.push(Unused {
                kind: UnusedKind::NeedlessMut,
                faded: vec![mutable.clone()],
                fix: Some(("remove the `mut`".into(), vec![(mutable, String::new())])),
                name,
            });
        }
    }
}

/// `mut ` of `mut total`: `keyword` and the space after it, right before `at`.
fn keyword_before(at: &Span, keyword: &str) -> Option<Span> {
    let text = at.source.content();
    let before = text[..at.start_offset].trim_end();
    let start = before.strip_suffix(keyword)?.len();
    let boundary = before[..start]
        .chars()
        .next_back()
        .is_none_or(|c| !c.is_alphanumeric() && c != '_');
    boundary.then(|| Span::from_range(start..at.start_offset, at.source.clone()))
}

fn items(
    ast: &Ast,
    names: &Names,
    used: &HashSet<DefId>,
    unseen: &Unseen,
    found: &mut Vec<Unused>,
) {
    let mut add = |kind, name: &som_ast::Ident| {
        // Not what the compiler wrote, like the method an invariant `@contract` becomes.
        if *name.span.get_text() != *name.name || unseen.names(&name.name) {
            return;
        }
        found.push(Unused {
            kind,
            faded: vec![name.span.clone()],
            name: name.name.to_string(),
            fix: None,
        });
    };
    for (f, func) in ast.funcs.iter() {
        let impl_ = names.impl_of(f);
        let in_trait_impl = impl_.is_some_and(|i| names.impls[i].trait_.is_some());
        let skip = !mine(ast, f)
            || func.visibility == Visibility::Public
            || &*func.name.name == "main"
            || func.test
            || func.body.is_none()
            || func.in_trait
            || in_trait_impl
            || func.name.name.starts_with('_');
        if !skip && !used.contains(&names.func(f)) {
            let kind = match impl_ {
                Some(_) => UnusedKind::UnusedMethod,
                None => UnusedKind::UnusedFunction,
            };
            add(kind, &func.name);
        }
    }
    for (s, strukt) in ast.structs.iter() {
        if !mine(ast, s) || strukt.visibility == Visibility::Public {
            continue;
        }
        if !used.contains(&names.strukt(s)) {
            let kind = match strukt.is_enum() {
                true => UnusedKind::UnusedEnum,
                false => UnusedKind::UnusedStruct,
            };
            add(kind, &strukt.name);
            continue;
        }
        for (variant, &def) in strukt.variants().iter().zip(names.variants(s)) {
            if !used.contains(&def) {
                add(UnusedKind::UnusedVariant, &variant.name);
            }
        }
    }
    for (c, konst) in ast.consts.iter() {
        let skip = !mine(ast, c)
            || konst.visibility == Visibility::Public
            || !konst.is_named()
            || konst.in_place
            || konst.name.name.starts_with('_');
        if !skip && names.try_const_def(c).is_some_and(|def| !used.contains(&def)) {
            add(UnusedKind::UnusedConstant, &konst.name);
        }
    }
}

fn imports(ast: &Ast, names: &Names, unseen: &Unseen, found: &mut Vec<Unused>) {
    for span in names.unused_imports(ast) {
        // `use som::c` named only in `@if WINDOWS { c::_putenv_s(…) }`: what it brings in is
        // called by its last name, or the one after `as`.
        let text = span.get_text();
        let named = (text.rsplit(|c: char| !c.is_alphanumeric() && c != '_'))
            .find(|w| !w.is_empty())
            .is_some_and(|last| unseen.names_in_file(last, span.source.identifier()));
        if named {
            continue;
        }
        let text = span.source.content();
        // The whole line, if the `use` is all that's on it.
        let line_start = text[..span.start_offset].rfind('\n').map_or(0, |n| n + 1);
        let mut end = span.start_offset + span.length;
        // `use a; fn main() {}`: its `;` goes with it.
        if let Some(rest) = text[end..].strip_prefix(';') {
            end += 1 + (rest.len() - rest.trim_start_matches([' ', '\t']).len());
        }
        let rest = &text[end..];
        let line_end = rest.find('\n').map_or(text.len(), |n| end + n + 1);
        let alone = text[line_start..span.start_offset].trim().is_empty()
            && text[end..line_end].trim().is_empty();
        let removed = match alone {
            true => Span::from_range(line_start..line_end, span.source.clone()),
            false => Span::from_range(span.start_offset..end, span.source.clone()),
        };
        let name = span.get_text().to_string();
        found.push(Unused {
            kind: UnusedKind::UnusedImport,
            faded: vec![span],
            fix: Some((format!("remove `{name}`"), vec![(removed, String::new())])),
            name,
        });
    }
}

/// Whether running `stmt` never goes on to what's after it.
fn stmt_leaves(ast: &Ast, typed: &Typed, stmt: Id<Stmt>) -> bool {
    match &ast.stmts[stmt] {
        Stmt::Return(_) | Stmt::Break(_) | Stmt::Continue(_) => true,
        Stmt::Expr(e) => expr_leaves(ast, typed, *e),
        Stmt::If {
            then,
            otherwise: Some(otherwise),
            ..
        } => list_leaves(ast, typed, then) && list_leaves(ast, typed, otherwise),
        _ => false,
    }
}

fn list_leaves(ast: &Ast, typed: &Typed, stmts: &[Id<Stmt>]) -> bool {
    stmts.iter().any(|&s| stmt_leaves(ast, typed, s))
}

fn expr_leaves(ast: &Ast, typed: &Typed, expr: Id<Expr>) -> bool {
    match &ast.exprs[expr] {
        Expr::Raise(_) | Expr::Impossible | Expr::Builtin => true,
        Expr::Call { .. } | Expr::MethodCall { .. } => typed.never_returns(expr),
        Expr::Block { stmts, value } => {
            list_leaves(ast, typed, stmts) || value.is_some_and(|v| expr_leaves(ast, typed, v))
        }
        Expr::Conditional {
            then, otherwise, ..
        } => expr_leaves(ast, typed, *then) && expr_leaves(ast, typed, *otherwise),
        _ => false,
    }
}

/// Code after a jump, and an `else` after a branch that always leaves.
fn jumps(ast: &Ast, typed: &Typed, found: &mut Vec<Unused>) {
    let mut lists: Vec<(&[Id<Stmt>], Option<Id<Expr>>)> = Vec::new();
    for (id, expr) in ast.exprs.iter() {
        if let Expr::Block { stmts, value } = expr
            && mine(ast, id)
        {
            lists.push((stmts, *value));
        }
    }
    // The `if` each `else if` is the `else` of, with that `if`'s own branch.
    let mut chained: HashMap<Id<Stmt>, (Id<Stmt>, &[Id<Stmt>])> = HashMap::new();
    for (id, stmt) in ast.stmts.iter() {
        if let Stmt::If {
            then,
            otherwise: Some(otherwise),
            ..
        } = stmt
            && let [only] = otherwise[..]
            && matches!(ast.stmts[only], Stmt::If { .. })
        {
            chained.insert(only, (id, then));
        }
    }
    // `if a { x } else if b { return } else { y }`: `y` going after the chain would run after
    // `x` too. Only when every branch before it leaves can an `else` in a chain go.
    let earlier_leave = |mut id: Id<Stmt>| {
        while let Some(&(parent, then)) = chained.get(&id) {
            if !list_leaves(ast, typed, then) {
                return false;
            }
            id = parent;
        }
        true
    };
    for (id, stmt) in ast.stmts.iter() {
        if !mine(ast, id) {
            continue;
        }
        match stmt {
            Stmt::Loop { body } | Stmt::While { body, .. } | Stmt::For { body, .. } => {
                lists.push((body, None))
            }
            Stmt::If {
                then, otherwise, ..
            } => {
                lists.push((then, None));
                if let Some(otherwise) = otherwise {
                    lists.push((otherwise, None));
                    // `@if GPU { return … } else { … }`: the `else` decides what code exists,
                    // and what's in it may not be there for the other branch's systems.
                    if ast.settled.contains(&id) || !earlier_leave(id) {
                        continue;
                    }
                    if let Some(found_else) = needless_else(ast, typed, id, then, otherwise) {
                        found.push(found_else);
                    }
                }
            }
            _ => {}
        }
    }
    for (stmts, value) in lists {
        let Some(at) = stmts.iter().position(|&s| stmt_leaves(ast, typed, s)) else {
            continue;
        };
        let after: Vec<&Span> = (stmts[at + 1..].iter().map(|&s| ast.stmts.span(s)))
            .chain(value.map(|v| ast.exprs.span(v)))
            .collect();
        let (Some(first), Some(last)) = (after.first(), after.last()) else {
            continue;
        };
        let jump = ast.stmts.span(stmts[at]);
        let in_order = first.source.identifier() == jump.source.identifier()
            && last.source.identifier() == jump.source.identifier()
            && jump.start_offset + jump.length <= first.start_offset
            && first.start_offset <= last.start_offset;
        if !in_order {
            continue;
        }
        // With the last statement's `;`, which would be left alone otherwise: `@impossible;`.
        let text = last.source.content();
        let mut end = last.start_offset + last.length;
        if text[end..].trim_start_matches([' ', '\t']).starts_with(';') {
            end += text[end..].find(';').map_or(0, |n| n + 1);
        }
        let span = Span::from_range(first.start_offset..end, first.source.clone());
        found.push(Unused {
            kind: UnusedKind::Unreachable,
            faded: vec![span.clone()],
            name: String::new(),
            fix: Some((
                "remove it".into(),
                vec![(whole_lines(&span), String::new())],
            )),
        });
    }
}

/// `span` with the rest of its first and last lines, if nothing else is on them.
pub(crate) fn whole_lines(span: &Span) -> Span {
    let text = span.source.content();
    let (start, end) = (span.start_offset, span.start_offset + span.length);
    let line_start = text[..start].rfind('\n').map_or(0, |n| n + 1);
    let line_end = text[end..].find('\n').map_or(text.len(), |n| end + n + 1);
    match text[line_start..start].trim().is_empty() && text[end..line_end].trim().is_empty() {
        true => Span::from_range(line_start..line_end, span.source.clone()),
        false => span.clone(),
    }
}

/// `if c { return 1 } else { … }`: the `else` and its braces, the `else` body going after the
/// `if` instead. Not when the body has `let`s, which would then be seen after it.
fn needless_else(
    ast: &Ast,
    typed: &Typed,
    id: Id<Stmt>,
    then: &[Id<Stmt>],
    otherwise: &[Id<Stmt>],
) -> Option<Unused> {
    if !list_leaves(ast, typed, then) || otherwise.is_empty() {
        return None;
    }
    let declares = |s: &Id<Stmt>| {
        matches!(
            ast.stmts[*s],
            Stmt::Let { .. } | Stmt::Const(_) | Stmt::Use(_)
        )
    };
    if otherwise.iter().any(declares) {
        return None;
    }
    let whole = ast.stmts.span(id);
    let last_then = ast.stmts.span(*then.last()?);
    let first_else = ast.stmts.span(otherwise[0]);
    let source = whole.source.clone();
    let text = source.content();
    let (then_end, else_start) = (
        last_then.start_offset + last_then.length,
        first_else.start_offset,
    );
    if then_end > else_start || last_then.source.identifier() != whole.source.identifier() {
        return None;
    }
    let between = &text[then_end..else_start];
    let keyword = then_end + between.find("else")?;
    let close_then = then_end + between[..keyword - then_end].rfind('}')?;
    let after_keyword = keyword + "else".len();
    let at = |range: std::ops::Range<usize>| Span::from_range(range, source.clone());
    // `else if`: only the `else` goes.
    let Some(open) = text[after_keyword..else_start]
        .find('{')
        .map(|n| after_keyword + n)
    else {
        let next =
            after_keyword + text[after_keyword..].len() - text[after_keyword..].trim_start().len();
        return Some(Unused {
            kind: UnusedKind::NeedlessElse,
            faded: vec![at(keyword..after_keyword)],
            name: "else".into(),
            fix: Some((
                "remove the `else`".into(),
                vec![(
                    at(close_then + 1..next),
                    "\n".to_string() + indent_of(text, whole.start_offset),
                )],
            )),
        });
    };
    let end = whole.start_offset + whole.length;
    if !text[..end].ends_with('}') {
        return None;
    }
    let close = end - 1;
    // The body, moved out a level: as indented as the `if`.
    let body = &text[open + 1..close];
    let lines: Vec<&str> = body.lines().filter(|l| !l.trim().is_empty()).collect();
    let common = (lines.iter())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let base = indent_of(text, whole.start_offset);
    let moved: Vec<String> = (lines.iter())
        .map(|l| {
            format!(
                "{base}{}",
                l.get(common..).unwrap_or(l.trim_start()).trim_end()
            )
        })
        .collect();
    let replacement = format!("\n{}", moved.join("\n"));
    Some(Unused {
        kind: UnusedKind::NeedlessElse,
        faded: vec![at(keyword..open + 1), at(close..end)],
        name: "else".into(),
        fix: Some((
            "remove the `else`".into(),
            vec![(at(close_then + 1..end), replacement)],
        )),
    })
}

/// The spaces before what's at `offset`, on its line.
fn indent_of(text: &str, offset: usize) -> &str {
    let line_start = text[..offset].rfind('\n').map_or(0, |n| n + 1);
    let line = &text[line_start..];
    &line[..line.len() - line.trim_start().len()]
}

/// `done == true`, `done != false`, of a `bool` that isn't optional.
fn comparisons(ast: &Ast, names: &Names, typed: &Typed, found: &mut Vec<Unused>) {
    let bool_ = typed.table.bool;
    for (id, expr) in ast.exprs.iter() {
        let Expr::Binary { op, lhs, rhs } = expr else {
            continue;
        };
        if !mine(ast, id) {
            continue;
        }
        let needless = |literal: Id<Expr>| match (op, &ast.exprs[literal]) {
            (BinOp::Equals, Expr::Bool(true)) | (BinOp::NotEquals, Expr::Bool(false)) => true,
            _ => false,
        };
        let (value, literal, literal_first) = match () {
            _ if needless(*rhs) => (*lhs, *rhs, false),
            _ if needless(*lhs) => (*rhs, *lhs, true),
            _ => continue,
        };
        // `flag == true` of a `bool?` says it holds `true`.
        let plain = |e: Id<Expr>| {
            // A variable's own type: what's compared may be read as what it holds.
            let declared = names.expr(e).and_then(|def| typed.try_local(def));
            typed.is_checked_expr(e)
                && typed.expr(e) == bool_
                && declared.is_none_or(|t| t == bool_)
                && !typed.is_wrapped(e)
        };
        if !plain(value) || !plain(literal) {
            continue;
        }
        let (value_span, literal_span) = (ast.exprs.span(value), ast.exprs.span(literal));
        if value_span.source.identifier() != literal_span.source.identifier() {
            continue;
        }
        let range = match literal_first {
            false => {
                value_span.start_offset + value_span.length
                    ..literal_span.start_offset + literal_span.length
            }
            true => literal_span.start_offset..value_span.start_offset,
        };
        if range.start >= range.end {
            continue;
        }
        let span = Span::from_range(range, value_span.source.clone());
        found.push(Unused {
            kind: UnusedKind::NeedlessComparison,
            faded: vec![span.clone()],
            name: literal_span.get_text().to_string(),
            fix: Some(("remove the comparison".into(), vec![(span, String::new())])),
        });
    }
}

/// Whether anything in `child` names the variable `def`, in a closure too.
fn mentions(ast: &Ast, names: &Names, child: Child, def: DefId) -> bool {
    let mut any = false;
    match child {
        Child::Expr(e) => {
            if names.expr(e) == Some(def) {
                return true;
            }
            ast.exprs[e].for_each_child(|c| any |= mentions(ast, names, c, def));
        }
        Child::Stmt(s) => ast.stmts[s].for_each_child(|c| any |= mentions(ast, names, c, def)),
    }
    any
}

/// Whether `child` may leave where it is, past the statements after it: a jump, a `?`, a
/// failure, or an `else` that does one.
fn may_leave(ast: &Ast, typed: &Typed, child: Child) -> bool {
    let mut any = false;
    match child {
        Child::Expr(e) => {
            if typed.never_returns(e) || matches!(
                ast.exprs[e],
                Expr::Raise(_)
                    | Expr::Impossible
                    | Expr::Builtin
                    | Expr::Propagate(_)
                    | Expr::Fallback { .. }
                    | Expr::Recover { .. }
            ) {
                return true;
            }
            ast.exprs[e].for_each_child(|c| any |= may_leave(ast, typed, c));
        }
        Child::Stmt(s) => {
            if matches!(ast.stmts[s], Stmt::Return(_) | Stmt::Break(_) | Stmt::Continue(_)) {
                return true;
            }
            ast.stmts[s].for_each_child(|c| any |= may_leave(ast, typed, c));
        }
    }
    any
}

/// Whether working out `expr` does nothing but give its value: numbers, variables and what's
/// made of them, which taking out changes nothing of.
fn plain_value(ast: &Ast, expr: Id<Expr>) -> bool {
    match &ast.exprs[expr] {
        Expr::Int(_) | Expr::Float(_) | Expr::Bool(_) | Expr::Var(_) => true,
        Expr::Field { object, .. } => plain_value(ast, *object),
        Expr::Cast { value, .. } | Expr::Neg(value) | Expr::Not(value) => plain_value(ast, *value),
        Expr::Binary { lhs, rhs, .. } => plain_value(ast, *lhs) && plain_value(ast, *rhs),
        _ => false,
    }
}

/// `x = 1` and then, with nothing reading `x` between, `x = 2`: the first is never read. So is
/// the value of `let mut x = 0` that's set straight after. Not where anything between may
/// leave, a loop's `break` or a `?`, which could have `x` read after it.
fn dead_stores(ast: &Ast, names: &Names, typed: &Typed, unseen: &Unseen, found: &mut Vec<Unused>) {
    let mut lists: Vec<&[Id<Stmt>]> = Vec::new();
    for (id, expr) in ast.exprs.iter() {
        if let Expr::Block { stmts, .. } = expr
            && mine(ast, id)
        {
            lists.push(stmts);
        }
    }
    for (id, stmt) in ast.stmts.iter() {
        if !mine(ast, id) {
            continue;
        }
        match stmt {
            Stmt::Loop { body } | Stmt::While { body, .. } | Stmt::For { body, .. } => lists.push(body),
            Stmt::If { then, otherwise, .. } => {
                lists.push(then);
                if let Some(otherwise) = otherwise {
                    lists.push(otherwise);
                }
            }
            _ => {}
        }
    }
    // What a statement sets, and the variable.
    let sets = |stmt: Id<Stmt>| -> Option<(DefId, Id<Expr>)> {
        let Stmt::Expr(e) = ast.stmts[stmt] else {
            return None;
        };
        let Expr::Assign { target, value } = ast.exprs[e] else {
            return None;
        };
        let Expr::Var(_) = ast.exprs[target] else {
            return None;
        };
        let def = names.expr(target)?;
        matches!(names.def(def).kind, DefKind::Local(_) | DefKind::Binding(_)).then_some((def, value))
    };
    for list in lists {
        for (i, &stmt) in list.iter().enumerate() {
            let (def, value, started) = match &ast.stmts[stmt] {
                Stmt::Let { mutable: true, value, .. } => match names.local(stmt) {
                    Some(def) => (def, *value, true),
                    None => continue,
                },
                _ => match sets(stmt) {
                    Some((def, value)) => (def, value, false),
                    None => continue,
                },
            };
            let name = names.def(def).name.to_string();
            if name.starts_with('_') || !mine(ast, stmt) {
                continue;
            }
            // The next statement that names it, with nothing that may leave before it.
            let mut next = None;
            for (j, &later) in list.iter().enumerate().skip(i + 1) {
                if mentions(ast, names, Child::Stmt(later), def) {
                    next = Some((j, later));
                    break;
                }
                if may_leave(ast, typed, Child::Stmt(later)) {
                    break;
                }
            }
            let Some((j, later)) = next else {
                continue;
            };
            let Some((overwritten, new_value)) = sets(later) else {
                continue;
            };
            if overwritten != def || mentions(ast, names, Child::Expr(new_value), def) {
                continue;
            }
            let span = ast.stmts.span(stmt).clone();
            if unseen.names_in(&name, function_around(ast, &span).as_ref().unwrap_or(&span)) {
                continue;
            }
            let removable = plain_value(ast, value);
            let (kind_span, fix) = match started {
                true => {
                    let init = ast.exprs.span(value).clone();
                    let assign = ast.stmts.span(later).clone();
                    let new_text = ast.exprs.span(new_value).get_text().to_string();
                    let fix = (removable && j == i + 1).then(|| {
                        (
                            format!("start {name} with {new_text}"),
                            vec![(init.clone(), new_text), (whole_lines(&assign), String::new())],
                        )
                    });
                    (init, fix)
                }
                false => {
                    let fix = removable
                        .then(|| ("remove it".to_string(), vec![(whole_lines(&span), String::new())]));
                    (span, fix)
                }
            };
            found.push(Unused {
                kind: match started {
                    true => UnusedKind::DeadStart,
                    false => UnusedKind::DeadStore,
                },
                faded: vec![kind_span],
                name,
                fix,
            });
        }
    }
}
