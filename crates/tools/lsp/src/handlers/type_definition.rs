//! From a value to where its type is defined.

use som_ast::{Expr, Span};
use som_driver::Analysis;
use som_resolve::DefKind;
use som_typeck::{Ty, TypeId};
use tower_lsp::lsp_types::{GotoDefinitionResponse, Location};

use super::Cursor;
use super::rename::uses_at;
use crate::convert;
use crate::index::{AstIndex, NodeRef};
use crate::references::Symbol;

pub(crate) fn type_definition(a: &Analysis, cursor: &Cursor) -> Option<GotoDefinitionResponse> {
    find(a, &cursor.file, cursor.offset).map(GotoDefinitionResponse::Scalar)
}

fn find(a: &Analysis, file: &str, offset: usize) -> Option<Location> {
    let symbol = uses_at(a, file, offset).map(|uses| uses.at.symbol);
    let ty = match (AstIndex::build(&a.ast).find_at(file, offset), symbol) {
        (Some(NodeRef::Type(id)), _) => {
            return convert::location(&a.names.def(a.names.ty(id)?).span);
        }
        // `x` in `Point { x: 1 }`, which is no expression of its own.
        (Some(NodeRef::Expr(id)), Some(field @ Symbol::Field(..)))
            if matches!(a.ast.exprs[id], Expr::Construct { .. }) =>
        {
            type_of(a, field)?
        }
        (Some(NodeRef::Expr(id)), _)
            if matches!(
                a.ast.exprs[id],
                Expr::Var(_)
                    | Expr::Field { .. }
                    | Expr::Call { .. }
                    | Expr::MethodCall { .. }
                    | Expr::Construct { .. }
            ) =>
        {
            a.typed.expr(id)
        }
        // A variable, parameter or field where it's declared.
        (_, Some(symbol)) => type_of(a, symbol)?,
        _ => return None,
    };
    convert::location(&defined(a, ty)?)
}

fn type_of(a: &Analysis, symbol: Symbol) -> Option<TypeId> {
    match symbol {
        Symbol::Def(def) => match a.names.def(def).kind {
            DefKind::Func(f) => Some(a.typed.func(f).ret),
            _ => a.typed.try_local(def),
        },
        Symbol::Field(owner, i) => match a.names.def(owner).kind {
            DefKind::Struct(s) => a.typed.fields(s).get(i).copied(),
            DefKind::Variant { strukt, index } => {
                let start = a.ast.structs[strukt].payload_start(index);
                a.typed.fields(strukt).get(start + i).copied()
            }
            _ => None,
        },
    }
}

/// Where the type `ty` is of is named: `Point`, for a `&Point`, a `Point?` or a `[Point; 4]` too; the trait, for an `any Show`.
fn defined(a: &Analysis, ty: TypeId) -> Option<Span> {
    match a.typed.ty(ty) {
        Ty::Ref { to, .. } | Ty::Ptr(to) | Ty::PtrSlice(to) | Ty::Optional(to) | Ty::Slice(to) => defined(a, *to),
        Ty::Array { element, .. } => defined(a, *element),
        Ty::Struct(def, _) | Ty::Any(def, _) | Ty::Param(def) => {
            Some(a.names.def(*def).span.clone())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{analyzed, offset_of};

    const SOURCE: &str = "struct Point { x: i32 }\n\
                          struct Line { from: Point, ends: [Point; 2] }\n\
                          fn line(at: &Point) -> Line = Line { from: Point { x: at.x }, ends: [Point { x: 1 }, Point { x: 2 }] }\n\
                          fn main() -> i32 { let made = line(&Point { x: 1 }); let e = made.ends; made.from.x + e.len }\n";

    /// Where the type of what's at the end of `before` is defined, as an offset.
    fn found(before: &str) -> Option<usize> {
        let (_dir, file, a) = analyzed(SOURCE);
        let offset = SOURCE.find(before).unwrap() + before.len() - 1;
        let location = find(&a, &file, offset)?;
        Some(offset_of(SOURCE, location.range.start))
    }

    #[test]
    fn a_value_goes_to_its_type() {
        let (point, line) = (SOURCE.find("Point"), SOURCE.find("Line"));
        for declared in ["fn line(at", "Line { from", "Point, ends", "let e"] {
            assert_eq!(found(declared), point, "{declared}");
        }
        for used in ["{ x: at", "made.ends", "made.from", "Line { from: P"] {
            assert_eq!(found(used), point, "{used}");
        }
        for made in ["let made", "= line", "; made", "fn line"] {
            assert_eq!(found(made), line, "{made}");
        }
    }

    #[test]
    fn a_number_has_nowhere_to_go() {
        assert_eq!(found("made.from.x"), None);
    }
}
