//! What an impl's parameters are, once every module is loaded.
//!
//! `impl Drop for Rc` is of every `Rc`: its parameters are the struct's own, `T` of `struct Rc<T>`, which may be
//! in a module read after it. Its `where` says more of those, or names others its trait is given. A method's own
//! `where` says what those of its impl have to be for the type to have it.

use som_ast::{
    Ast, Bound, Func, Generic, Id, Ident, Impl, Item, ModuleId, Path, TypeExpr,
};
use som_base::message::code;
use som_base::{Message, msg};
use std::collections::HashSet;

use crate::ParseError;

/// Gives each `impl Drop for Rc` of the unit being compiled the struct's parameters, and each function what its
/// `where` says.
pub fn settle_impls(ast: &mut Ast) -> Vec<ParseError> {
    let mut errors = Vec::new();
    let modules: Vec<ModuleId> = (ast.modules.iter_with_ids())
        .map(|(m, _)| m)
        .filter(|m| m.unit() == ast.unit)
        .collect();
    let mut in_impls = HashSet::new();
    for m in modules {
        for i in 0..ast.modules[m].items.len() {
            let Item::Impl(block) = &ast.modules[m].items[i] else {
                continue;
            };
            let mut block = block.clone();
            in_impls.extend(block.methods.iter().copied());
            let known = settle_impl(ast, m, &mut block, &mut errors);
            for &method in &block.methods {
                settle_method(ast, &block, method, known, &mut errors);
            }
            ast.modules[m].items[i] = Item::Impl(block);
        }
    }
    let functions: Vec<Id<Func>> = (ast.funcs.iter())
        .filter(|(id, f)| id.unit() == ast.unit && !f.wheres.is_empty() && !in_impls.contains(id))
        .map(|(id, _)| id)
        .collect();
    for id in functions {
        settle_wheres(ast, id, None, &mut errors);
    }
    errors
}

/// Gives a bare impl its struct's parameters. Whether all its parameters are known: not when there's no such
/// struct, which name resolution says.
fn settle_impl(ast: &mut Ast, module: ModuleId, block: &mut Impl, errors: &mut Vec<ParseError>) -> bool {
    let mut known = true;
    if block.bare {
        match declared(ast, module, &block.target) {
            Some((at, theirs)) => {
                inherit(ast, module, block, at, theirs);
                block.bare = false;
            }
            None => known = false,
        }
    }
    if known {
        check_named(ast, block, errors);
    }
    known
}

/// Has `block`, of a bare name in `module`, have the parameters `theirs`, declared in module `at`, and say so in
/// its target: `Rc<T>`.
fn inherit(ast: &mut Ast, module: ModuleId, block: &mut Impl, at: ModuleId, theirs: Vec<Generic>) {
    let said = std::mem::take(&mut block.generics);
    let before = said.len();
    let from = (at != module).then_some(at);
    let mut generics: Vec<Generic> = theirs.iter().map(|g| inherited(ast, g, from)).collect();
    block.target_args = (theirs.iter())
        .map(|g| {
            let span = block.target.span();
            let name = Ident {
                name: g.name.name.clone(),
                span: span.clone(),
            };
            let path = Path {
                segments: vec![name],
                written: None,
            };
            let named = TypeExpr::Named {
                path,
                args: Vec::new(),
            };
            ast.types.alloc(named, span)
        })
        .collect();
    for generic in said {
        match generics.iter_mut().find(|g| g.name.name == generic.name.name) {
            Some(theirs) => theirs.say(generic),
            None => generics.push(generic),
        }
    }
    for &method in &block.methods {
        let own = ast.funcs.get_mut(method).generics.split_off(before);
        ast.funcs.get_mut(method).generics = generics.iter().cloned().chain(own).collect();
    }
    block.generics = generics;
}

/// A struct's parameter as an impl's: without its default, and with types of its own, as names are kept by where
/// they're written.
fn inherited(ast: &mut Ast, generic: &Generic, from: Option<ModuleId>) -> Generic {
    Generic {
        name: generic.name.clone(),
        ty: generic.ty.map(|ty| copied(ast, ty)),
        bounds: (generic.bounds.iter())
            .map(|b| Bound {
                args: b.args.iter().map(|&a| copied(ast, a)).collect(),
                assoc: (b.assoc.iter())
                    .map(|(name, ty)| (name.clone(), copied(ast, *ty)))
                    .collect(),
                as_type: b.as_type.map(|ty| copied(ast, ty)),
                from: b.from.or(from),
                ..b.clone()
            })
            .collect(),
        signature: generic.signature.map(|ty| copied(ast, ty)),
        default: None,
        from: generic.from.or(from),
    }
}

/// `ty` written again, each type in it one of its own.
fn copied(ast: &mut Ast, ty: Id<TypeExpr>) -> Id<TypeExpr> {
    let mut copy = ast.types[ty].clone();
    for part in parts_mut(&mut copy) {
        *part = copied(ast, *part);
    }
    let span = ast.types.span(ty).clone();
    ast.types.alloc(copy, span)
}

/// The types `ty` is made of.
fn parts_mut(ty: &mut TypeExpr) -> Vec<&mut Id<TypeExpr>> {
    match ty {
        TypeExpr::Unit
        | TypeExpr::Primitive(_)
        | TypeExpr::Pointer
        | TypeExpr::Int(_)
        | TypeExpr::Bool(_)
        | TypeExpr::Infer => Vec::new(),
        TypeExpr::PointerTo(to)
        | TypeExpr::Optional(to)
        | TypeExpr::Elements(to)
        | TypeExpr::Reference { to, .. }
        | TypeExpr::Slice { element: to, .. }
        | TypeExpr::ConstField { object: to, .. } => vec![to],
        TypeExpr::Named { args, .. }
        | TypeExpr::Any { args, .. }
        | TypeExpr::Call { args, .. }
        | TypeExpr::Tuple { elements: args, .. } => args.iter_mut().collect(),
        TypeExpr::Array { element, len } => vec![element, len],
        TypeExpr::Binary { lhs, rhs, .. } => vec![lhs, rhs],
        TypeExpr::Failable { ok, errors } => {
            std::iter::once(ok).chain(errors.iter_mut().flatten()).collect()
        }
        TypeExpr::Fn { params, returns } => params.iter_mut().chain(returns).collect(),
    }
}

/// The plain names in `ty`: `T` and `N` of `[T; N]`.
fn names_in(ast: &Ast, ty: Id<TypeExpr>, out: &mut HashSet<Box<str>>) {
    let mut ty = ast.types[ty].clone();
    if let TypeExpr::Named { path, .. } = &ty {
        out.insert(path.segments[0].name.clone());
    }
    for part in parts_mut(&mut ty) {
        names_in(ast, *part, out);
    }
}

/// Every parameter a `where` names is one of its struct's or in what the impl is of: `where K is Hash` on a
/// `Stack<T>` is a mistake.
fn check_named(ast: &Ast, block: &Impl, errors: &mut Vec<ParseError>) {
    let mut named = HashSet::new();
    named.insert(block.target.segments[0].name.clone());
    let args = block.trait_.iter().flat_map(|(_, args)| args);
    for &ty in block.target_args.iter().chain(&block.target_ty).chain(args) {
        names_in(ast, ty, &mut named);
    }
    // `S` of `F is fn(S) -> bool`: said by what `F` is.
    for generic in &block.generics {
        let bounds = (generic.bounds.iter())
            .flat_map(|b| b.args.iter().copied().chain(b.assoc.iter().map(|(_, ty)| *ty)));
        for ty in bounds.chain(generic.signature) {
            names_in(ast, ty, &mut named);
        }
    }
    for generic in &block.generics {
        if !named.contains(&generic.name.name) {
            errors.push(unknown(&generic.name, block, msg!["it isn't in what this impl is for either"]));
        }
    }
    if let (Some(first), Some(&constant)) = (block.generics.first(), block.consts.first()) {
        errors.push(ParseError::new(
            ast.consts[constant].name.span.clone(),
            "a constant can't be in an impl block with type parameters",
            msg![
                "it would be one value for every ",
                code(first.name.name.to_string()),
                "; put it outside the block, as a module's constant"
            ],
        ));
    }
}

fn unknown(name: &Ident, block: &Impl, hint: Message) -> ParseError {
    ParseError::new(
        name.span.clone(),
        msg![
            code(name.name.to_string()),
            " isn't a parameter of ",
            code(block.target.to_string())
        ],
        hint,
    )
}

/// What a method's `where` says, of its impl's parameters, whose names are all known if `known`.
fn settle_method(ast: &mut Ast, block: &Impl, method: Id<Func>, known: bool, errors: &mut Vec<ParseError>) {
    let Some(first) = ast.funcs[method].wheres.first() else {
        return;
    };
    if block.trait_.is_some() {
        errors.push(ParseError::new(
            first.name.span.clone(),
            msg!["a ", code("where"), " on a method of a trait's impl"],
            msg!["whoever has the trait has all its methods; put it on the impl, after what it's for"],
        ));
        return;
    }
    if known {
        settle_wheres(ast, method, Some(block), errors);
    }
}

/// Has `func`'s parameters be what its `where` says.
fn settle_wheres(ast: &mut Ast, func: Id<Func>, block: Option<&Impl>, errors: &mut Vec<ParseError>) {
    for said in ast.funcs[func].wheres.clone() {
        let generics = &mut ast.funcs.get_mut(func).generics;
        match generics.iter_mut().find(|g| g.name.name == said.name.name) {
            Some(generic) => generic.say(said),
            None => errors.push(match block {
                Some(block) => unknown(&said.name, block, msg!["and this function has none of that name"]),
                None => ParseError::new(
                    said.name.span.clone(),
                    msg![code(said.name.name.to_string()), " isn't a parameter of this function"],
                    msg!["one of its own is written after its name: ", code(format!("fn name<{}>(…)", said.name.name))],
                ),
            }),
        }
    }
}

/// The parameters of the struct, enum or distinct type `path` names in `module`, and the module it's in: the
/// nearest of that name, as name resolution finds it.
pub(crate) fn declared(ast: &Ast, module: ModuleId, path: &Path) -> Option<(ModuleId, Vec<Generic>)> {
    // `Url::Scheme`, the enum written as a field's type in `Url`, before a `Scheme` in a module `Url`.
    if let Some(nested) = path.nested() {
        let qualifier = &path.qualifier()[..path.segments.len() - 2];
        if let Some(found) = declared_as(ast, module, qualifier, &nested) {
            return Some(found);
        }
    }
    declared_as(ast, module, path.qualifier(), &path.name().name)
}

/// [`declared`], of the item `name` in the modules `qualifier` means.
fn declared_as(ast: &Ast, module: ModuleId, qualifier: &[Ident], name: &str) -> Option<(ModuleId, Vec<Generic>)> {
    let modules = match qualifier {
        [] => {
            let prelude = ast.module_where(|m| *m.name == *som_lang::PRELUDE_MODULE);
            let near = std::iter::once(module).chain(uses(ast, module, false)).chain(prelude);
            with_reexports(ast, near.collect())
        }
        qualifier => {
            let qualifier: Vec<&str> = qualifier.iter().map(|q| &*q.name).collect();
            with_reexports(ast, called(ast, module, &qualifier))
        }
    };
    modules.into_iter().find_map(|m| {
        ast.modules[m].items.iter().find_map(|item| match item {
            Item::Struct(s) if *ast.structs[*s].name.name == *name => {
                Some((m, ast.structs[*s].generics.clone()))
            }
            Item::Alias(a) if *a.name.name == *name => match a.distinct {
                true => Some((m, a.generics.clone())),
                // Another name for a type, which says its own arguments.
                false => Some((m, Vec::new())),
            },
            _ => None,
        })
    })
}

/// The modules `module` `use`s, or only those it `pub use`s.
fn uses(ast: &Ast, module: ModuleId, public: bool) -> Vec<ModuleId> {
    (ast.modules[module].items.iter())
        .filter_map(|item| match item {
            Item::Use(u) if u.public || !public => {
                let path = u.path.to_string();
                ast.module_where(|m| *m.name == *path)
            }
            _ => None,
        })
        .collect()
}

/// `modules`, each followed by what it passes on through `pub use`.
fn with_reexports(ast: &Ast, mut todo: Vec<ModuleId>) -> Vec<ModuleId> {
    let mut seen = Vec::new();
    todo.reverse();
    while let Some(m) = todo.pop() {
        if !seen.contains(&m) {
            seen.push(m);
            todo.extend(uses(ast, m, true).into_iter().rev());
        }
    }
    seen
}

/// The modules `qualifier` can mean in `module`: one it `use`s, by the name it calls it, or one by its full name.
fn called(ast: &Ast, module: ModuleId, qualifier: &[&str]) -> Vec<ModuleId> {
    let full = qualifier.join("::");
    let used = (ast.modules[module].items.iter()).filter_map(|item| match item {
        Item::Use(u) => {
            let called = u.alias.as_ref().unwrap_or(u.path.name());
            let path = u.path.to_string();
            let path = match &full.strip_prefix(&*called.name)? {
                &"" => path,
                rest => format!("{path}{}", rest.strip_prefix("::").map(|r| format!("::{r}"))?),
            };
            ast.module_where(|m| *m.name == *path)
        }
        _ => None,
    });
    let by_name = ast.module_where(|m| *m.name == *full);
    let own = &ast.modules[module].unit;
    let of_unit = ast.module_where(|m| m.name.is_empty() && *m.unit == *full && m.unit == *own);
    used.chain(by_name).chain(of_unit).collect()
}
