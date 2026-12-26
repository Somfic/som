use som_ast::TypeExpr;
use som_resolve::DefKind;
use tower_lsp::lsp_types::CompletionItem;

use super::Request;
use super::items::{Insert, def_items, module_defs};
use crate::lookup::{module_path, modules_in_scope};
use crate::text_scan::{TypeSlot, type_slot};

/// `impl ` lists traits and types, `impl Add for ` types, `<T is ` traits and aliases of
/// functions' types: from the modules in
/// scope by name, from others by theirs.
pub(super) fn complete(request: &Request) -> Option<Vec<CompletionItem>> {
    let slot = type_slot(request.text, request.offset)?;
    let a = request.a;
    let (here, in_scope) = modules_in_scope(a, request.file, request.offset);
    let wants_traits = slot != TypeSlot::Type;
    let wants_types = slot != TypeSlot::Trait;
    let mut items = Vec::new();
    for (m, module) in a.ast.modules.iter_with_ids() {
        let qualify = (!in_scope.contains(&m) && m != here && !module.name.is_empty())
            .then(|| module_path(a, m));
        let name = |n: &str| match qualify {
            Some(module) => format!("{module}::{n}"),
            None => n.to_string(),
        };
        for def in module_defs(a, m) {
            let d = a.names.def(def);
            let fits = match d.kind {
                DefKind::Trait(_) => wants_traits,
                DefKind::Struct(_) | DefKind::Distinct { .. } => wants_types,
                // `P is Predicate`: an alias of a function's type is a bound too.
                DefKind::Alias { ty } => {
                    wants_types || matches!(a.ast.types[ty], TypeExpr::Fn { .. })
                }
                _ => false,
            };
            if fits && request.visible(def) {
                items.extend(def_items(a, def, name(&d.name), Insert::TYPE));
            }
        }
    }
    Some(items)
}
