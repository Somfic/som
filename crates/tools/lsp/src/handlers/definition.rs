use std::path::Path;

use som_ast::{Expr, Id, Span, Stmt};
use som_driver::Analysis;
use tower_lsp::lsp_types::{
    DocumentLink, GotoDefinitionResponse, Location, LocationLink, Range, Url,
    request::GotoDeclarationResponse,
};

use super::Cursor;
use super::rename::uses_at;
use crate::convert;
use crate::index::{AstIndex, NodeRef};
use crate::lookup::{extern_links, field_definition, jump_span, loop_header, loop_of};
use crate::origin;
use crate::references::Symbol;

pub(crate) fn definition(a: &Analysis, cursor: &Cursor) -> Option<GotoDefinitionResponse> {
    let (file, offset) = (&cursor.file, cursor.offset);
    if let Some((_, generated)) = extern_links(a, file)
        .into_iter()
        .find(|(span, _)| (span.start_offset..=span.start_offset + span.length).contains(&offset))
    {
        return Url::from_file_path(generated).ok().map(|uri| {
            GotoDefinitionResponse::Scalar(Location {
                uri,
                range: Range::default(),
            })
        });
    }
    // On a definition's own name, itself: the editor then shows its references instead.
    let uses = uses_at(a, file, offset);
    if let Some(uses) = &uses
        && uses.at.definition
    {
        return convert::location(&uses.at.span).map(GotoDefinitionResponse::Scalar);
    }
    // A variant in a pattern, `Set(a, v) =>`, or an attribute, `@Copy`: patterns and
    // attributes aren't in the index.
    if let Some(uses) = &uses
        && let Some(definition) = (uses.matching.iter()).find(|o| o.definition)
        && (in_pattern(a, &uses.at.span) || is_attribute(a, &uses.at.symbol, &uses.at.span))
    {
        return convert::location(&definition.span).map(GotoDefinitionResponse::Scalar);
    }
    let target: Span = match AstIndex::build(&a.ast).find_at(file, offset)? {
        NodeRef::Expr(id) => expr_definition(a, id)?,
        // `test` of `test::return` is the function; `return`, the type it's written with.
        NodeRef::Type(id) => {
            let def = crate::lookup::part_segment(a, id, offset).or(a.names.ty(id))?;
            a.names.def(def).span.clone()
        }
        NodeRef::Stmt(id) => return loop_link(a, id),
        // In a file generated from a header, a declaration's definition is its C one.
        NodeRef::Func(id) => {
            return origin::of_func(a, id)
                .and_then(origin::location)
                .map(GotoDefinitionResponse::Scalar);
        }
        NodeRef::Struct(id) => {
            let location = origin::of_name(&a.ast.structs[id].name).and_then(origin::location);
            return location.map(GotoDefinitionResponse::Scalar);
        }
    };
    convert::location(&target).map(GotoDefinitionResponse::Scalar)
}

fn expr_definition(a: &Analysis, id: Id<Expr>) -> Option<Span> {
    let def = match &a.ast.exprs[id] {
        Expr::Var(_) | Expr::Call { .. } | Expr::Construct { .. } => {
            a.typed.callee(id, &a.names)?
        }
        Expr::MethodCall { .. } => a.typed.method(id)?,
        Expr::Field { object, .. } => match a.typed.method(id) {
            // A property, `list.len`.
            Some(d) => d,
            None => return field_definition(a, *object, a.typed.field(id)),
        },
        _ => return None,
    };
    Some(a.names.def(def).span.clone())
}

/// Whether `symbol` is an attribute, and `span` where it's used as one, `Copy` in `@Copy`.
fn is_attribute(a: &Analysis, symbol: &Symbol, span: &Span) -> bool {
    matches!(*symbol, Symbol::Def(def) if a.names.attribute_on(&a.ast, def).is_some())
        && span.source.content()[..span.start_offset].ends_with('@')
}

/// Whether `span` is within one of the program's patterns.
fn in_pattern(a: &Analysis, span: &Span) -> bool {
    (a.ast.patterns.iter()).any(|(id, _)| {
        let pattern = a.ast.patterns.span(id);
        pattern.source.identifier() == span.source.identifier()
            && pattern.start_offset <= span.start_offset
            && span.start_offset + span.length <= pattern.start_offset + pattern.length
    })
}

/// From all of `break x` to the loop it leaves, so the editor underlines all of it.
fn loop_link(a: &Analysis, id: Id<Stmt>) -> Option<GotoDefinitionResponse> {
    let (from, to) = (jump_span(a, id)?, loop_of(a, id)?);
    let to = loop_header(a, to);
    let target_uri = Url::from_file_path(to.source.identifier()).ok()?;
    let target = convert::span_to_range(&to);
    Some(GotoDefinitionResponse::Link(vec![LocationLink {
        origin_selection_range: Some(convert::span_to_range(&from)),
        target_uri,
        target_range: target,
        target_selection_range: target,
    }]))
}

/// For a function or struct imported from C: its declaration in the header.
pub(crate) fn declaration(a: &Analysis, cursor: &Cursor) -> Option<GotoDeclarationResponse> {
    let origin = match AstIndex::build(&a.ast).find_at(&cursor.file, cursor.offset)? {
        NodeRef::Func(id) => origin::of_func(a, id),
        NodeRef::Struct(id) => origin::of_name(&a.ast.structs[id].name),
        NodeRef::Expr(id) => {
            let def = match &a.ast.exprs[id] {
                Expr::MethodCall { .. } | Expr::Field { .. } => a.typed.method(id),
                _ => a.typed.callee(id, &a.names),
            };
            def.and_then(|d| origin::of_def(a, d))
        }
        NodeRef::Type(id) => a.names.ty(id).and_then(|d| origin::of_def(a, d)),
        NodeRef::Stmt(_) => None,
    };
    origin
        .and_then(origin::location)
        .map(GotoDeclarationResponse::Scalar)
}

/// The library and header names in `extern`s, to the som generated from them; and in a file
/// generated from a header, each function's and struct's name, to its C declaration.
pub(crate) fn document_links(a: &Analysis, file: &str) -> Vec<DocumentLink> {
    let mut links: Vec<DocumentLink> = extern_links(a, file)
        .into_iter()
        .filter_map(|(span, generated)| {
            Some(DocumentLink {
                range: convert::span_to_range(&span),
                target: Some(Url::from_file_path(&generated).ok()?),
                tooltip: Some(format!("Open {}", relative(&generated, file))),
                data: None,
            })
        })
        .collect();

    let origins = som_driver::origins(Path::new(file));
    let names = (a.ast.funcs.iter().map(|(_, f)| &f.name))
        .chain(a.ast.structs.iter().map(|(_, s)| &s.name));
    for ident in names {
        if ident.span.source.identifier() != file {
            continue;
        }
        let Some((header, line)) = origins.get(&*ident.name) else {
            continue;
        };
        let name = header.file_name().unwrap_or_default().to_string_lossy();
        links.push(DocumentLink {
            range: convert::span_to_range(&ident.span),
            target: origin::header_url(header, *line),
            tooltip: Some(format!("Open {name}:{line}")),
            data: None,
        });
    }
    links
}

/// `path` from the directory of `file`: `.build/imports/raylib.som`.
fn relative(path: &Path, file: &str) -> String {
    Path::new(file)
        .parent()
        .and_then(|dir| path.strip_prefix(dir).ok())
        .unwrap_or(path)
        .display()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::analyzed;

    const ENUM: &str = "enum I { Clear, Set(a: i32, v: i32) }\n\
                        fn run(i: I) -> i32 = match i { Clear => 0, Set(a, v) => a + v, I::Set(a, _) => a };\n\
                        fn main() -> i32 = run(I::Set(1, 2)) + run(I::Clear);\n";

    /// Where go to definition from the `nth` `name` in `source` lands, as an offset.
    fn target_in(source: &str, name: &str, nth: usize) -> Option<usize> {
        let (_dir, file, a) = analyzed(source);
        let offset = source.match_indices(name).nth(nth).unwrap().0 + 1;
        let cursor = Cursor { file, text: source.to_string(), offset };
        match definition(&a, &cursor)? {
            GotoDefinitionResponse::Scalar(l) => {
                let line = l.range.start.line as usize;
                let before: usize = source.lines().take(line).map(|l| l.len() + 1).sum();
                Some(before + l.range.start.character as usize)
            }
            other => panic!("{other:?}"),
        }
    }

    fn target(name: &str, nth: usize) -> Option<usize> {
        target_in(ENUM, name, nth)
    }

    #[test]
    fn a_variant_goes_to_its_definition() {
        let set = ENUM.find("Set").unwrap();
        let clear = ENUM.find("Clear").unwrap();
        let sets: Vec<_> = (1..4).map(|nth| target("Set", nth)).collect();
        let clears: Vec<_> = (1..3).map(|nth| target("Clear", nth)).collect();
        assert_eq!((sets, clears), (vec![Some(set); 3], vec![Some(clear); 2]));
    }

    #[test]
    fn an_attribute_goes_to_its_declaration() {
        let source = "@attribute(Struct)\nstruct Shiny {}\n\
                      trait Mark {}\n\
                      @for T in @Shiny {\n    impl Mark for T {}\n}\n\
                      @Shiny\nstruct Point { x: i32 }\n\
                      fn main() -> i32 = 0;\n";
        let declared = source.find("Shiny").unwrap();
        // Above the struct, and in the `@for`.
        let uses: Vec<_> = (1..3).map(|nth| target_in(source, "Shiny", nth)).collect();
        assert_eq!(uses, vec![Some(declared); 2]);
    }

    /// Above a field, given something or not.
    #[test]
    fn a_fields_attribute_goes_to_its_declaration() {
        let source = "@attribute(Field)\nstruct Step { by: i32 = 1 }\n\
                      struct Point {\n    @Step(2)\n    x: i32,\n    @Step\n    y: i32,\n}\n\
                      fn main() -> i32 = 0;\n";
        let declared = source.find("Step").unwrap();
        let uses: Vec<_> = (1..3).map(|nth| target_in(source, "Step", nth)).collect();
        assert_eq!(uses, vec![Some(declared); 2]);
    }

    /// `test` of `test::return` goes to the function; `return`, to the type it returns.
    #[test]
    fn a_parts_function_and_part_go_to_each() {
        let source = "fn test(a: i32) -> string = \"{a}\"\n\
                      type A = test::return\n\
                      type B = test::a\n\
                      fn main() -> i32 = 0\n";
        let function = source.find("test").unwrap();
        let returns = source.find("string").unwrap();
        let param = source.find("i32").unwrap();
        // The 2nd `test` is in `test::return`, the 3rd in `test::a`.
        assert_eq!(target_in(source, "test", 1), Some(function));
        assert_eq!(target_in(source, "return", 0), Some(returns));
        let a = source.find("test::a").unwrap() + "test::".len();
        assert_eq!(target_at(source, a), Some(param));
    }

    fn target_at(source: &str, offset: usize) -> Option<usize> {
        let (_dir, file, a) = analyzed(source);
        let cursor = Cursor { file, text: source.to_string(), offset };
        match definition(&a, &cursor)? {
            GotoDefinitionResponse::Scalar(l) => {
                let line = l.range.start.line as usize;
                let before: usize = source.lines().take(line).map(|l| l.len() + 1).sum();
                Some(before + l.range.start.character as usize)
            }
            other => panic!("{other:?}"),
        }
    }
}
