//! Who can see what. `pub`: everyone. `mod`: the item's module, the folder it's in. Without
//! either: its own file, and for a member (a field, or a method or property of an impl block)
//! also its type's impl blocks, wherever they are. Making a struct with `Name { … }` sets each
//! of its fields, so each has to be visible, as in Rust. A trait's methods, and those of its implementations, are
//! as visible as the trait. What isn't an item (a variable, a type parameter) is always seen.

use som_ast::{Ast, Func, Id, Item, ModuleId, Struct, Visibility};
use som_base::message::code;
use som_base::{Fix, Span, msg};

use crate::names::{DefId, DefKind, Names};

/// Where a name is used: its module, its file, and the type whose impl block it's in, if any.
#[derive(Clone, Copy)]
pub struct Viewer<'a> {
    /// `None` where no module has the file.
    pub module: Option<ModuleId>,
    pub file: &'a str,
    pub owner: Option<DefId>,
}

/// What limits who sees an item: its visibility, and for a member, its type.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug)]
pub struct Access {
    pub visibility: Visibility,
    /// The type it's a method or property of.
    pub owner: Option<DefId>,
}

/// The functions named as function `def` is in its module that `viewer` can see, `def` first if it's
/// one: a file's own `helper` isn't another file's. All of them if it can see none, for saying so.
pub fn seen_overloads(ast: &Ast, names: &Names, def: DefId, viewer: Viewer) -> Vec<DefId> {
    let all = names.overloads(def);
    if all.len() < 2 {
        return all;
    }
    let seen: Vec<DefId> = (all.iter().copied())
        .filter(|&d| hidden(ast, names, d, viewer).is_none())
        .collect();
    if seen.is_empty() { all } else { seen }
}

/// Whether no code sees both functions `f` and `g` of one module: each private to a file of its own.
pub fn never_seen_together(ast: &Ast, names: &Names, f: Id<Func>, g: Id<Func>) -> bool {
    let private = |f: Id<Func>| {
        ast.funcs[f].visibility == Visibility::Private && names.impl_of(f).is_none() && !ast.funcs[f].in_trait
    };
    let file = |f: Id<Func>| ast.funcs[f].name.span.source.identifier();
    private(f) && private(g) && file(f) != file(g)
}

/// The struct whose field has enum `s` written as its type: `Url` for `Url::Scheme`, which is
/// that struct's as the field is.
fn declared_in(ast: &Ast, names: &Names, s: Id<Struct>) -> Option<DefId> {
    let (owner, _) = ast.structs[s].name.name.rsplit_once("::")?;
    let module = names.def(names.strukt(s)).module;
    ast.modules[module].items.iter().find_map(|item| match item {
        Item::Struct(o) if *ast.structs[*o].name.name == *owner => Some(names.strukt(*o)),
        _ => None,
    })
}

/// What limits who sees `def`; `None` if anyone can.
pub fn access(ast: &Ast, names: &Names, def: DefId) -> Option<Access> {
    let item = |visibility| {
        Some(Access {
            visibility,
            owner: None,
        })
    };
    match names.def(def).kind {
        DefKind::Func(f) => {
            let func = &ast.funcs[f];
            if func.in_trait {
                return None;
            }
            match names.impl_of(f) {
                // An implementation of a trait has what the trait promises: as visible as it.
                Some(i) if names.impls[i].trait_.is_some() => None,
                Some(i) => Some(Access {
                    visibility: func.visibility,
                    owner: names.impls[i].owner,
                }),
                None => item(func.visibility),
            }
        }
        // A variant is as visible as the enum.
        DefKind::Struct(s) | DefKind::Variant { strukt: s, .. } => Some(Access {
            visibility: ast.structs[s].visibility,
            owner: declared_in(ast, names, s),
        }),
        DefKind::Trait(t) => item(ast.traits[t].visibility),
        DefKind::Const(c) => Some(Access {
            visibility: ast.consts[c].visibility,
            // One in an impl block is its type's, as a method is.
            owner: names.const_owner(c),
        }),
        DefKind::Alias { ty } | DefKind::Distinct { ty } => (ast.modules.iter())
            .flat_map(|m| &m.items)
            .find_map(|i| match i {
                Item::Alias(alias) if alias.ty == ty => Some(alias.visibility),
                _ => None,
            })
            .and_then(item),
        _ => None,
    }
}

/// Why something can't be seen from where it's used, for saying so.
#[derive(Clone, Debug)]
pub struct Hidden {
    pub limit: Limit,
    pub defined_at: Span,
    pub fix: Option<Fix>,
}

/// Whether code at `viewer` can see `def`.
pub fn can_see(ast: &Ast, names: &Names, def: DefId, viewer: Viewer) -> bool {
    hidden(ast, names, def, viewer).is_none()
}

/// Why `def` can't be seen at `viewer`; `None` if it can.
pub fn hidden(ast: &Ast, names: &Names, def: DefId, viewer: Viewer) -> Option<Hidden> {
    let access = access(ast, names, def)?;
    let defined = names.def(def);
    let item = match defined.kind {
        DefKind::Func(f) => Some(ast.funcs.span(f)),
        DefKind::Struct(s) | DefKind::Variant { strukt: s, .. } => Some(ast.structs.span(s)),
        DefKind::Trait(t) => Some(ast.traits.span(t)),
        DefKind::Const(c) => Some(ast.consts.span(c)),
        _ => None,
    };
    check(
        ast,
        names,
        access,
        defined.module,
        &defined.span,
        item,
        viewer,
    )
}

/// Why field `index` of struct `s` can't be seen at `viewer`; `None` if it can. Without
/// `pub` or `mod`, a field is its struct's: only its impl blocks see it.
pub fn hidden_field(
    ast: &Ast,
    names: &Names,
    s: Id<Struct>,
    index: usize,
    viewer: Viewer,
) -> Option<Hidden> {
    let field = &ast.structs[s].fields[index];
    let owner = names.strukt(s);
    let access = Access {
        visibility: field.visibility,
        owner: Some(owner),
    };
    let at = &field.name.span;
    check(
        ast,
        names,
        access,
        names.def(owner).module,
        at,
        Some(at),
        viewer,
    )
}

/// Whether something with `access`, defined at `defined_at` in `module`, is hidden from
/// `viewer`. `item` is where its declaration starts, where `pub` or `mod` would go.
fn check(
    ast: &Ast,
    names: &Names,
    access: Access,
    module: ModuleId,
    defined_at: &Span,
    item: Option<&Span>,
    viewer: Viewer,
) -> Option<Hidden> {
    let file = defined_at.source.identifier();
    let unit = &ast.modules[module].unit;
    let same_library = viewer.module.is_some_and(|m| ast.modules[m].unit == *unit);
    let limit = match (access.visibility, access.owner) {
        (Visibility::Public, _) => return None,
        (Visibility::Package, _) if same_library => return None,
        (Visibility::Module, _) if Some(module) == viewer.module => return None,
        (Visibility::Private, _) if file == viewer.file => return None,
        (Visibility::Private, Some(owner)) if viewer.owner == Some(owner) => return None,
        (Visibility::Package, _) => Limit::Package(unit.to_string()),
        (Visibility::Module, _) => Limit::Module(ast.modules[module].name.to_string()),
        (Visibility::Private, owner) => {
            let file = std::path::Path::new(file)
                .file_name()
                .map_or(file.to_string(), |n| n.to_string_lossy().into_owned());
            match owner {
                Some(owner) => Limit::Type(file, names.def(owner).name.to_string()),
                None => Limit::File(file),
            }
        }
    };
    Some(Hidden {
        limit,
        defined_at: defined_at.clone(),
        fix: item.map(|item| {
            let keyword = if Some(module) == viewer.module {
                "mod"
            } else if same_library {
                "pkg"
            } else {
                "pub"
            };
            fix(item, keyword)
        }),
    })
}

/// What something is limited to, for saying so: its file, its module, its package (`""` for
/// the program's own), or a member's file and type.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub enum Limit {
    File(String),
    Module(String),
    Package(String),
    Type(String, String),
}

/// A fix for something whose declaration starts at `item`: `keyword` put in front of it, or in
/// place of the `mod` or `pkg` it has.
fn fix(item: &Span, keyword: &str) -> Fix {
    let content = item.source.content();
    let before = content[..item.start_offset].trim_end();
    let had = ["mod", "pkg"].into_iter().find(|k| before.ends_with(k));
    let edit = if let Some(had) = had {
        let at = before.len() - had.len()..before.len();
        (Span::from_range(at, item.source.clone()), keyword.to_string())
    } else {
        (item.before(), format!("{keyword} "))
    };
    Fix {
        title: msg!["make it ", code(keyword)],
        edits: vec![edit],
    }
}

/// The error for `name`, used at `span` but hidden from there.
pub fn diagnostic(name: &str, span: &Span, hidden: &Hidden) -> som_base::Diagnostic {
    use som_base::{Diagnostic, Label};
    let (message, defined) = match &hidden.limit {
        Limit::File(file) => (
            msg![code(name), " is private to ", code(file)],
            msg!["defined here, without ", code("pub"), ", ", code("pkg"), " or ", code("mod")],
        ),
        Limit::Module(module) => (
            msg![code(name), " is only usable in module ", code(module)],
            msg!["defined here as ", code("mod")],
        ),
        Limit::Package(library) if library.is_empty() => (
            msg![code(name), " is only usable in the program"],
            msg!["defined here as ", code("pkg")],
        ),
        Limit::Package(library) => (
            msg![code(name), " is only usable in package ", code(library)],
            msg!["defined here as ", code("pkg")],
        ),
        Limit::Type(file, owner) => (
            msg![code(name), " is private to ", code(owner)],
            msg![
                "defined here: only ",
                code(file),
                " and ",
                code(owner),
                "'s impl blocks can use it"
            ],
        ),
    };
    let d = Diagnostic::error(message)
        .with_label(Label::primary(span.clone(), "used here"))
        .with_label(Label::secondary(hidden.defined_at.clone(), defined));
    match &hidden.fix {
        Some(fix) => d.with_fix(fix.clone()),
        None => d,
    }
}
