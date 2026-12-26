//! Who calls a function, and what it calls.

use som_ast::{Func, Id, Item, Span};
use som_driver::Analysis;
use som_resolve::{DefId, DefKind};
use tower_lsp::lsp_types::{
    CallHierarchyIncomingCall, CallHierarchyItem, CallHierarchyOutgoingCall, Range, SymbolKind, Url,
};

use super::Cursor;
use super::rename::uses_at;
use crate::convert;
use crate::lookup::within;
use crate::references::{self, Occurrence, Symbol, family};

/// The function named at the cursor.
pub(crate) fn prepare(a: &Analysis, cursor: &Cursor) -> Option<Vec<CallHierarchyItem>> {
    Some(vec![item(a, func_at(a, cursor)?)?])
}

/// What calls the function at the cursor, or gives it to be called, each with where it does. A
/// trait's method is called wherever one of its implementations is; one of those, wherever the
/// trait's is too, as which one runs isn't known there.
pub(crate) fn incoming(a: &Analysis, cursor: &Cursor) -> Option<Vec<CallHierarchyIncomingCall>> {
    let func = func_at(a, cursor)?;
    let own = Symbol::Def(a.names.func(func));
    let in_trait =
        |symbol: &Symbol| matches!(symbol_func(a, *symbol), Some(f) if a.ast.funcs[f].in_trait);
    let mut called = family(a, own);
    if !in_trait(&own) {
        called.retain(|symbol| *symbol == own || in_trait(symbol));
    }
    let mut calls: Vec<CallHierarchyIncomingCall> = Vec::new();
    for call in uses(a).filter(|o| called.contains(&o.symbol)) {
        let Some(from) = caller(a, &call.span) else {
            continue;
        };
        let range = convert::span_to_range(&call.span);
        match calls.iter_mut().find(|c| same(&c.from, &from)) {
            Some(known) => add(&mut known.from_ranges, range),
            None => calls.push(CallHierarchyIncomingCall {
                from,
                from_ranges: vec![range],
            }),
        }
    }
    Some(calls)
}

/// What the function at the cursor calls, or gives to be called, each with where it does.
pub(crate) fn outgoing(a: &Analysis, cursor: &Cursor) -> Option<Vec<CallHierarchyOutgoingCall>> {
    let func = func_at(a, cursor)?;
    let span = a.ast.funcs.span(func);
    let mut calls: Vec<CallHierarchyOutgoingCall> = Vec::new();
    for call in uses(a).filter(|o| within(&o.span, span)) {
        // Not what a function written inside it calls.
        if enclosing(a, &call.span).is_none_or(|f| a.ast.funcs.span(f) != span) {
            continue;
        }
        let Some(to) = symbol_func(a, call.symbol).and_then(|f| item(a, f)) else {
            continue;
        };
        let range = convert::span_to_range(&call.span);
        match calls.iter_mut().find(|c| same(&c.to, &to)) {
            Some(known) => add(&mut known.from_ranges, range),
            None => calls.push(CallHierarchyOutgoingCall {
                to,
                from_ranges: vec![range],
            }),
        }
    }
    Some(calls)
}

fn uses(a: &Analysis) -> impl Iterator<Item = Occurrence> {
    references::occurrences(a)
        .into_iter()
        .filter(|o| !o.definition)
}

fn add(ranges: &mut Vec<Range>, range: Range) {
    if !ranges.contains(&range) {
        ranges.push(range);
    }
}

/// Whether both are the same place: an `@for` writes a function for each of its values.
fn same(a: &CallHierarchyItem, b: &CallHierarchyItem) -> bool {
    a.uri == b.uri && a.selection_range == b.selection_range
}

fn func_at(a: &Analysis, cursor: &Cursor) -> Option<Id<Func>> {
    symbol_func(a, uses_at(a, &cursor.file, cursor.offset)?.at.symbol)
}

fn symbol_func(a: &Analysis, symbol: Symbol) -> Option<Id<Func>> {
    let Symbol::Def(def) = symbol else {
        return None;
    };
    match a.names.def(def).kind {
        DefKind::Func(f) => Some(f),
        _ => None,
    }
}

/// The innermost function `span` is in.
fn enclosing(a: &Analysis, span: &Span) -> Option<Id<Func>> {
    (a.ast.funcs.iter())
        .map(|(f, _)| f)
        // A parameter's default is a function of its own, which nobody wrote.
        .filter(|&f| !som_lang::is_default_name(&a.ast.funcs[f].name.name))
        .filter(|&f| within(span, a.ast.funcs.span(f)))
        .min_by_key(|&f| a.ast.funcs.span(f).length)
}

/// What a call at `span` is in: a function, or a constant that's worked out with it.
fn caller(a: &Analysis, span: &Span) -> Option<CallHierarchyItem> {
    if let Some(f) = enclosing(a, span) {
        return item(a, f);
    }
    // `@one()` is a constant of its own, which has no name.
    let (id, constant) = (a.ast.consts.iter())
        .find(|(id, c)| !c.in_place && within(span, a.ast.consts.span(*id)))?;
    hierarchy_item(
        constant.name.name.to_string(),
        SymbolKind::CONSTANT,
        None,
        a.ast.consts.span(id),
        &constant.name.span,
    )
}

fn item(a: &Analysis, f: Id<Func>) -> Option<CallHierarchyItem> {
    let func = &a.ast.funcs[f];
    let block = a.names.impl_of(f).map(|i| &a.names.impls[i]);
    let is_method = block.is_some() || func.in_trait;
    let detail = match block {
        Some(block) => match &a.ast.modules[block.module].items[block.item] {
            Item::Impl(written) => match block.trait_ {
                Some(trait_) => format!("{} for {}", a.names.def(trait_).name, written.target),
                None => written.target.to_string(),
            },
            _ => String::new(),
        },
        None => module_of(a, a.names.func(f)),
    };
    hierarchy_item(
        func.name.name.to_string(),
        if is_method {
            SymbolKind::METHOD
        } else {
            SymbolKind::FUNCTION
        },
        Some(detail).filter(|detail| !detail.is_empty()),
        a.ast.funcs.span(f),
        &func.name.span,
    )
}

fn module_of(a: &Analysis, def: DefId) -> String {
    a.ast.modules[a.names.def(def).module].name.to_string()
}

fn hierarchy_item(
    name: String,
    kind: SymbolKind,
    detail: Option<String>,
    span: &Span,
    name_span: &Span,
) -> Option<CallHierarchyItem> {
    Some(CallHierarchyItem {
        name,
        kind,
        tags: None,
        detail,
        uri: Url::from_file_path(name_span.source.identifier()).ok()?,
        range: convert::span_to_range(&span.merge(name_span)),
        selection_range: convert::span_to_range(name_span),
        data: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::analyzed;

    const SOURCE: &str = "trait Size { pub fn size(&self) -> i32 }\n\
                          struct Small { x: i32 }\n\
                          struct Big { x: i32 }\n\
                          impl Size for Small { fn size(&self) -> i32 = one() }\n\
                          impl Size for Big { fn size(&self) -> i32 = one() + one() }\n\
                          fn one() -> i32 = 1\n\
                          fn any_size<T is Size>(t: &T) -> i32 = t.size()\n\
                          @const LIMIT: i32 = @one()\n\
                          fn main() -> i32 { let s = Small { x: 1 }; any_size(&s) + s.size() + Big { x: LIMIT }.size() }\n";

    /// Each call as `name (detail) × times`.
    fn calls(at: &str, incoming_: bool) -> Vec<String> {
        let (_dir, file, a) = analyzed(SOURCE);
        let offset = SOURCE.find(at).unwrap() + at.len() - 1;
        let cursor = Cursor {
            file,
            text: SOURCE.into(),
            offset,
        };
        let shown = |item: &CallHierarchyItem, times: usize| match &item.detail {
            Some(detail) if item.kind == SymbolKind::METHOD => {
                format!("{} ({detail}) x{times}", item.name)
            }
            _ => format!("{} x{times}", item.name),
        };
        let mut found: Vec<String> = match incoming_ {
            true => (incoming(&a, &cursor).unwrap().iter())
                .map(|c| shown(&c.from, c.from_ranges.len()))
                .collect(),
            false => (outgoing(&a, &cursor).unwrap().iter())
                .map(|c| shown(&c.to, c.from_ranges.len()))
                .collect(),
        };
        found.sort();
        found
    }

    #[test]
    fn a_functions_callers_are_functions_and_constants() {
        assert_eq!(
            calls("fn one", true),
            [
                "LIMIT x1",
                "size (Size for Big) x2",
                "size (Size for Small) x1"
            ]
        );
    }

    #[test]
    fn an_implementation_is_called_through_its_trait_too() {
        assert_eq!(calls("Small { fn size", true), ["any_size x1", "main x1"]);
        assert_eq!(calls("pub fn size", true), ["any_size x1", "main x2"]);
    }

    #[test]
    fn what_a_function_calls() {
        assert_eq!(
            calls("fn main", false),
            [
                "any_size x1",
                "size (Size for Big) x1",
                "size (Size for Small) x1"
            ]
        );
        assert_eq!(calls("fn one", false), Vec::<String>::new());
    }
}
