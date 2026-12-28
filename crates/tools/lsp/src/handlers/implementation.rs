//! From a trait to its implementations, from its method to each one's, and from a type to its
//! impl blocks.

use som_ast::Item;
use som_driver::Analysis;
use som_resolve::{DefKind, ImplDef};
use tower_lsp::lsp_types::Location;

use super::Cursor;
use super::rename::uses_at;
use crate::convert;
use crate::references::{Symbol, family};

pub(crate) fn implementations(a: &Analysis, cursor: &Cursor) -> Option<Vec<Location>> {
    let Symbol::Def(def) = uses_at(a, &cursor.file, cursor.offset)?.at.symbol else {
        return None;
    };
    let blocks = |wanted: &dyn Fn(&ImplDef) -> bool| -> Vec<Location> {
        (a.names.impls.iter())
            .filter(|block| wanted(block))
            .filter_map(|block| target(a, block))
            .collect()
    };
    let mut found = match a.names.def(def).kind {
        DefKind::Trait(_) => blocks(&|block| block.trait_ == Some(def)),
        // An attribute's are those of an `@for` over what's marked with it.
        DefKind::Struct(s) if a.ast.structs[s].attribute_on.is_some() => {
            blocks(&|block| block.owner == Some(def) || block.attribute == Some(def))
        }
        DefKind::Struct(_) | DefKind::Primitive(_) | DefKind::Ptr | DefKind::PtrSlice | DefKind::Distinct { .. } => {
            blocks(&|block| block.owner == Some(def))
        }
        // The trait's own is what they implement.
        DefKind::Func(_) => (family(a, Symbol::Def(def)).into_iter())
            .filter_map(|symbol| match symbol {
                Symbol::Def(def) => Some(a.names.def(def)),
                Symbol::Field(..) => None,
            })
            .filter(|def| matches!(def.kind, DefKind::Func(f) if a.names.impl_of(f).is_some()))
            .filter_map(|def| convert::location(&def.span))
            .collect(),
        _ => return None,
    };
    // An `@for` writes the same block for each of its values.
    let mut seen = Vec::new();
    found.retain(|location| {
        let new = !seen.contains(location);
        if new {
            seen.push(location.clone());
        }
        new
    });
    Some(found)
}

/// Where a block says what it's for: `Point` in `impl Show for Point`.
fn target(a: &Analysis, block: &ImplDef) -> Option<Location> {
    let Item::Impl(written) = &a.ast.modules[block.module].items[block.item] else {
        return None;
    };
    match written.target_ty {
        Some(ty) => convert::location(a.ast.types.span(ty)),
        None => convert::location(&written.target.span()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{analyzed, offset_of};

    const SOURCE: &str = "trait Size { pub fn size(&self) -> i32 }\n\
                          struct Small { x: i32 }\n\
                          struct Big { x: i32 }\n\
                          impl Size for Small { fn size(&self) -> i32 = 1 }\n\
                          impl Size for Big { fn size(&self) -> i32 = 9 }\n\
                          impl Big { fn new() -> Big = Big { x: 1 } }\n\
                          fn main() -> i32 { let b = Big::new(); b.size() + Small { x: 1 }.size() }\n";

    /// The implementations of what's at the `nth` `name`, as offsets.
    fn found(name: &str, nth: usize) -> Vec<usize> {
        let (_dir, file, a) = analyzed(SOURCE);
        let offset = SOURCE.match_indices(name).nth(nth).unwrap().0 + 1;
        let cursor = Cursor {
            file,
            text: SOURCE.into(),
            offset,
        };
        let locations = implementations(&a, &cursor).unwrap_or_default();
        (locations.iter())
            .map(|l| offset_of(SOURCE, l.range.start))
            .collect()
    }

    fn at(text: &str, within: &str) -> usize {
        SOURCE.find(text).unwrap() + text.find(within).unwrap()
    }

    #[test]
    fn a_trait_goes_to_what_implements_it() {
        let blocks = vec![at("Size for Small", "Small"), at("Size for Big", "Big")];
        assert_eq!(found("Size", 0), blocks);
        assert_eq!(found("Size for", 1), blocks);
    }

    #[test]
    fn a_traits_method_goes_to_each_ones_from_wherever_it_is_named() {
        let methods = vec![
            at("Small { fn size", "size"),
            at("Size for Big { fn size", "size"),
        ];
        assert_eq!(found("size", 0), methods);
        assert_eq!(found("size()", 0), methods);
    }

    #[test]
    fn a_type_goes_to_its_blocks() {
        assert_eq!(
            found("Big", 0),
            vec![at("Size for Big", "Big"), at("impl Big", "Big")]
        );
        assert_eq!(found("main", 0), Vec::<usize>::new());
    }
}
