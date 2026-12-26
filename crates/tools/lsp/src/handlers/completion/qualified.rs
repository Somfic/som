use som_ast::{Id, Struct, Trait};
use som_resolve::{DefId, DefKind};
use tower_lsp::lsp_types::{CompletionItem, CompletionItemKind};

use super::Request;
use super::items::{
    assoc_const_items, method_item, module_defs, module_items, snippet_item, type_member_item,
    variant_snippet,
};
use crate::docs::{describe, doc_of, markdown, signature, variant_text};
use crate::lookup::{find_struct, module_named, modules_in_scope, undeclared_library};
use crate::text_scan::qualifier;
use som_driver::targets::{self, LibcKind};

pub(super) enum Answer {
    Items(Vec<CompletionItem>),
    /// What the path names can't be used here.
    Nothing,
    NotQualified,
}

/// After a path and `::`: what's in the module, type or trait it names. `raylib::` lists
/// what's in `raylib`, where its `extern "raylib"` is.
pub(super) fn complete(request: &Request) -> Answer {
    let Some(path) = qualifier(request.text, request.offset) else {
        return Answer::NotQualified;
    };
    let a = request.a;
    let (here, _) = modules_in_scope(a, request.file, request.offset);
    // What isn't a module is named by its last part: `Hash` in `som::traits::Hash`.
    let last = path.rsplit("::").next().unwrap_or(path);
    let items = if let Some(m) = module_named(a, path, request.file, request.offset) {
        if undeclared_library(a, here, m) {
            return Answer::Nothing;
        }
        let mut items = module_items(a, m, None, request.insert, &|def| request.visible(def));
        if *a.ast.modules[m].name == *som_lang::LIBC_MODULE {
            let others = other_systems_libc(&items);
            items.extend(others);
            for item in &mut items {
                label_availability(item);
            }
        }
        items
    } else if let Some(owner) = a.names.primitives_named(last) {
        primitive_items(request, owner)
    } else if let Some((t, _)) = (a.ast.traits.iter()).find(|(_, t)| *t.name.name == *last) {
        trait_method_items(request, t)
    } else if let Some(s) = find_struct(a, path, request.file, request.offset) {
        let mut items = struct_items(request, s);
        // Where a type goes, `Window::title` is the type of its field `title`.
        if !request.insert.value {
            items.extend(field_part_items(request, s));
        }
        items
    } else if !request.insert.value
        && let Some(f) = part_owner_func(request, path)
    {
        func_part_items(request, f)
    } else {
        Vec::new()
    };
    Answer::Items(items)
}

/// The function `path` names, `test` or `Window::open`, whose parts are types.
fn part_owner_func(request: &Request, path: &str) -> Option<Id<som_ast::Func>> {
    let a = request.a;
    let def = match path.rsplit_once("::") {
        Some((owner, name)) => {
            let s = find_struct(a, owner, request.file, request.offset)?;
            a.names.method(a.names.strukt(s), name)?
        }
        None => {
            let (_, in_scope) = modules_in_scope(a, request.file, request.offset);
            (in_scope.into_iter().flat_map(|m| module_defs(a, m)))
                .find(|&d| &*a.names.def(d).name == path && matches!(a.names.def(d).kind, DefKind::Func(_)))?
        }
    };
    match a.names.def(def).kind {
        DefKind::Func(f) if request.visible(def) => Some(f),
        _ => None,
    }
}

/// `test::return` and `test::a`: the types a function gives and takes.
fn func_part_items(request: &Request, f: Id<som_ast::Func>) -> Vec<CompletionItem> {
    let a = request.a;
    let func = &a.ast.funcs[f];
    let part = |label: &str, ty: Id<som_ast::TypeExpr>, what: &str| CompletionItem {
        label: label.to_string(),
        kind: Some(CompletionItemKind::TYPE_PARAMETER),
        detail: Some(a.ast.type_text(ty)),
        documentation: markdown(Some(what.to_string())),
        ..Default::default()
    };
    let returns = func.returns.map(|ty| part(som_lang::RETURN_PART, ty, "The type it returns."));
    (func.params.iter())
        .filter_map(|p| Some(part(&p.name.name, p.ty?, "The type of this parameter.")))
        .chain(returns)
        .collect()
}

/// `Window::title`: the types of the fields of struct `s` that can be seen from here.
fn field_part_items(request: &Request, s: Id<Struct>) -> Vec<CompletionItem> {
    let a = request.a;
    (a.ast.structs[s].fields.iter().enumerate())
        .filter(|&(i, _)| {
            som_resolve::visibility::hidden_field(&a.ast, &a.names, s, i, request.viewer).is_none()
        })
        .map(|(_, field)| CompletionItem {
            label: field.name.name.to_string(),
            kind: Some(CompletionItemKind::FIELD),
            detail: Some(a.ast.type_text(field.ty)),
            documentation: markdown(field.doc.clone()),
            ..Default::default()
        })
        .collect()
}

/// What the C library has only on other systems than the one being compiled for, which
/// `som::c` doesn't load: `_getpid` on Windows, for code in an `@if WINDOWS`.
fn other_systems_libc(loaded: &[CompletionItem]) -> Vec<CompletionItem> {
    (targets::libc_declarations().iter())
        .filter(|d| !loaded.iter().any(|item| item.label == d.name))
        .map(|d| CompletionItem {
            label: d.name.clone(),
            kind: Some(match d.kind {
                LibcKind::Func => CompletionItemKind::FUNCTION,
                LibcKind::Struct => CompletionItemKind::STRUCT,
                LibcKind::Const => CompletionItemKind::CONSTANT,
            }),
            detail: Some({
                let declared = d.text.trim_start_matches("pub ").trim_end_matches(';');
                match d.kind {
                    LibcKind::Func => format!("extern {declared}"),
                    _ => declared.to_string(),
                }
            }),
            documentation: markdown(targets::availability_note(&d.name)),
            ..Default::default()
        })
        .collect()
}

/// `only windows` beside a C library name not on every system.
fn label_availability(item: &mut CompletionItem) {
    let Some(label) = targets::availability_label(&item.label) else {
        return;
    };
    let details = item.label_details.get_or_insert_with(Default::default);
    details.description = Some(label);
}

/// `i32::` lists its constants, functions and methods.
fn primitive_items(request: &Request, owner: DefId) -> Vec<CompletionItem> {
    let a = request.a;
    let mut items = assoc_const_items(a, owner, &|def| request.visible(def));
    for (name, method) in a.names.methods_of(owner) {
        if !request.visible(method) {
            continue;
        }
        let DefKind::Func(f) = a.names.def(method).kind else {
            continue;
        };
        items.push(type_member_item(
            a,
            f,
            owner,
            name,
            request.insert,
            doc_of(a, method),
        ));
    }
    items
}

/// `Hash::` lists the trait's methods, to call on any type implementing it:
/// `Hash::hash(&value, &mut hasher)`.
fn trait_method_items(request: &Request, t: Id<Trait>) -> Vec<CompletionItem> {
    let a = request.a;
    (a.ast.traits[t].methods.iter())
        .map(|&f| {
            let name = &a.ast.funcs[f].name.name;
            method_item(
                a,
                f,
                name,
                0,
                request.insert,
                signature(a, f),
                doc_of(a, a.names.func(f)),
            )
        })
        .collect()
}

/// `Shape::` lists its variants, then its constants and methods.
fn struct_items(request: &Request, s: Id<Struct>) -> Vec<CompletionItem> {
    let a = request.a;
    let mut items: Vec<CompletionItem> = (a.ast.structs[s].variants().iter().enumerate())
        .map(|(i, variant)| {
            snippet_item(
                variant.name.name.to_string(),
                CompletionItemKind::ENUM_MEMBER,
                variant_snippet(a, s, i, request.insert),
                variant_text(a, s, i),
                markdown(variant.doc.clone()),
            )
        })
        .collect();
    let owner = a.names.strukt(s);
    // `Url::Scheme`, the enum written as a field's type.
    let inside = som_ast::nested_name(&a.ast.structs[s].name.name, "");
    for item in &a.ast.modules[a.names.def(owner).module].items {
        if let som_ast::Item::Struct(nested) = item
            && let Some(name) = a.ast.structs[*nested].name.name.strip_prefix(&*inside)
            && request.visible(a.names.strukt(*nested))
        {
            items.push(snippet_item(
                name.to_string(),
                CompletionItemKind::ENUM,
                None,
                format!("enum {}", a.ast.structs[*nested].name.name),
                markdown(a.ast.structs[*nested].doc.clone()),
            ));
        }
    }
    items.extend(assoc_const_items(a, owner, &|def| request.visible(def)));
    for (name, method) in a.names.methods_of(owner) {
        if !request.visible(method) {
            continue;
        }
        let item = match a.names.def(method).kind {
            DefKind::Func(f) => {
                type_member_item(a, f, owner, name, request.insert, doc_of(a, method))
            }
            _ => snippet_item(
                name.to_string(),
                CompletionItemKind::METHOD,
                None,
                describe(a, method),
                markdown(doc_of(a, method)),
            ),
        };
        items.push(item);
    }
    items
}
