use tower_lsp::lsp_types::{Command, CompletionItem, CompletionItemKind, Range, TextEdit};

use super::Request;
use super::items::{module_items, module_items_with};
use crate::docs::describe;
use crate::lookup::{declares_library, locals_at, module_path, modules_in_scope, undeclared_library};

/// The editor's command that saves the file, so a module's import is loaded.
const SAVE_COMMAND: &str = "workbench.action.files.save";

/// Where nothing more specific goes: the variables in scope, the modules and what's in them,
/// the modules that could be imported, and the keywords.
pub(super) fn complete(request: &Request) -> Vec<CompletionItem> {
    let a = request.a;
    let mut items: Vec<CompletionItem> = locals_at(a, request.file, request.offset)
        .into_iter()
        .map(|def| CompletionItem {
            label: a.names.def(def).name.to_string(),
            kind: Some(CompletionItemKind::VARIABLE),
            detail: Some(describe(a, def)),
            // Ahead of the modules' items that match as well: `ar` is `arr` before `Array`.
            sort_text: Some(format!("0{}", a.names.def(def).name)),
            ..Default::default()
        })
        .collect();
    items.extend(module_completions(request));
    items.extend(import_completions(request));
    let keywords = som_lexer::KEYWORDS.iter().chain(som_lexer::CONTEXTUAL_KEYWORDS);
    items.extend(keywords.map(|keyword| CompletionItem {
        label: keyword.to_string(),
        kind: Some(CompletionItemKind::KEYWORD),
        ..Default::default()
    }));
    items
}

/// This file's module, and the modules it `use`s, by bare name; other modules by theirs, so
/// `rayl` finds `raylib::init_window`. A library's only where its `extern` is written.
fn module_completions(request: &Request) -> Vec<CompletionItem> {
    let a = request.a;
    let (here, in_scope) = modules_in_scope(a, request.file, request.offset);
    let mut items = Vec::new();
    let visible = |def| request.visible(def);
    for (m, module) in a.ast.modules.iter_with_ids() {
        if undeclared_library(a, here, m) {
            continue;
        }
        if in_scope.contains(&m) {
            let needs_module = |def| a.scopes.needs_module(&a.ast, &a.names, def, here, request.file);
            items.extend(module_items(a, m, None, request.insert, &|def| visible(def) && !needs_module(def)));
            // `io::println`: a function or constant is written with its module.
            if let Some(called) = som_resolve::own_name(&a.ast, m) {
                let theirs = |def| visible(def) && needs_module(def);
                items.extend(module_items(a, m, Some(called), request.insert, &theirs));
            }
        }
        if m != here && !module.name.is_empty() {
            items.push(CompletionItem {
                label: module_path(a, m).to_string(),
                kind: Some(CompletionItemKind::MODULE),
                ..Default::default()
            });
            // A module not imported: none of C's, and its `extern` functions only if this
            // file has an `extern` for its library, as `printf` isn't what's meant by `print`.
            let declared = declares_library(a, here, m);
            let libc = *module.name == *som_lang::LIBC_MODULE;
            if !in_scope.contains(&m) && (declared || !libc) {
                items.extend(module_items_with(
                    a,
                    m,
                    Some(module_path(a, m)),
                    request.insert,
                    declared,
                    &visible,
                ));
            }
        }
    }
    items
}

/// Modules that aren't imported yet: choosing one adds the import. Libraries are offered in
/// `extern "` instead.
fn import_completions(request: &Request) -> Vec<CompletionItem> {
    let a = request.a;
    let loaded = |name: &str| a.ast.modules.iter().any(|m| *m.name == *name);
    (request.importable.modules.iter())
        .filter(|name| !loaded(name))
        .map(|name| {
            let line = format!("use {name};");
            CompletionItem {
                label: name.clone(),
                kind: Some(CompletionItemKind::MODULE),
                detail: Some(format!("add {line}")),
                insert_text: Some(format!("{name}::")),
                additional_text_edits: Some(vec![TextEdit {
                    range: Range::default(),
                    new_text: format!("{line}\n"),
                }]),
                // Its functions can be listed once the import is saved.
                command: Some(Command {
                    title: "save".into(),
                    command: SAVE_COMMAND.into(),
                    arguments: None,
                }),
                ..Default::default()
            }
        })
        .collect()
}
