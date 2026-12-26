//! A type written by its name in its own impl block, `Http` in `impl Http { fn new() -> Http }`:
//! `Self` says the same. Only by what's written, as the formatter, which sees one file, writes it
//! too: a name counts where nothing in the file could make it mean something else.

use std::collections::HashMap;

use som_ast::{Ast, Expr, Id, Impl, Item, Path, Span, TypeExpr};

/// A method or constant of an impl block: where it is in its file, and the block.
struct Member<'a> {
    start: usize,
    end: usize,
    block: &'a Impl,
}

/// The types of the program's own code, not its libraries', that could be written `Self`: each
/// what `Self` goes in place of, `Http`, or `List<T>` with its arguments. Patterns don't take
/// `Self`, and a generic type's name without its arguments leaves them to be worked out, which
/// `Self` says something else about: both are left alone.
pub fn could_be_self(ast: &Ast) -> Vec<Span> {
    let members = members(ast);
    if members.is_empty() {
        return Vec::new();
    }
    // The block `span` is in, if it's in a member of one.
    let block_at = |span: &Span| {
        let of_file = members.get(span.source.identifier())?;
        let after = of_file.partition_point(|m| m.start <= span.start_offset);
        let member = &of_file[after.checked_sub(1)?];
        (span.start_offset + span.length <= member.end).then_some(member.block)
    };
    // What an `@for` wrote has the span of what it was written from, which says something else.
    let named = |path: &Path| {
        let first = &path.segments[0];
        let block = block_at(&first.span)?;
        let same = path.written.is_none()
            && first.name == block.target.name().name
            && *first.span.get_text() == *first.name;
        same.then_some((block, first.span.clone()))
    };
    let mut found = Vec::new();
    for (id, ty) in ast.types.of_unit(ast.unit) {
        if let TypeExpr::Named { path, args } = ty
            && path.segments.len() == 1
            && let Some((block, name)) = named(path)
            && same_args(ast, args, &block.target_args)
        {
            let whole = ast.types.span(id);
            match args.is_empty() {
                true => found.push(name),
                false if whole.get_text().ends_with('>') => found.push(whole.clone()),
                false => {}
            }
        }
    }
    for (id, expr) in ast.exprs.of_unit(ast.unit) {
        let path = match expr {
            // `Http { … }`; not `f(x: 1)`, a call.
            Expr::Construct { ty, args, .. }
                if args.is_empty() && (ty.segments.len() == 2 || !ast.named_calls.contains(&id)) =>
            {
                ty
            }
            Expr::Call { callee, owner_args, .. } if owner_args.is_empty() && callee.segments.len() == 2 => callee,
            Expr::Var(path) if path.segments.len() == 2 => path,
            _ => continue,
        };
        if path.segments.len() <= 2
            && let Some((block, name)) = named(path)
            && block.target_args.is_empty()
        {
            found.push(name);
        }
    }
    // Once each: an `@for`'s body is written out once for each value.
    found.sort_by(|a, b| {
        (a.source.identifier(), a.start_offset).cmp(&(b.source.identifier(), b.start_offset))
    });
    found.dedup_by(|a, b| a.source.identifier() == b.source.identifier() && a.start_offset == b.start_offset);
    found
}

/// The members of the program's own impl blocks where `Self` is the type the block names, by
/// file, in the order written.
fn members(ast: &Ast) -> HashMap<&str, Vec<Member<'_>>> {
    let mut members: HashMap<&str, Vec<Member>> = HashMap::new();
    for (_, module) in ast.modules.iter_with_ids().filter(|(m, _)| m.unit() == ast.unit) {
        for item in &module.items {
            let Item::Impl(block) = item else { continue };
            let name = &block.target.name().name;
            // `impl Queue`, of a type that isn't known, so whether it has parameters isn't either; an associated
            // type of the type's own name.
            let unclear = block.target_ty.is_some()
                || block.attribute.is_some()
                // One the compiler makes, whose members are where the struct is declared.
                || block.written.is_none()
                || block.target.segments.len() != 1
                || block.bare
                || block.types.iter().any(|(t, _)| t.name == *name);
            if unclear {
                continue;
            }
            let methods = (block.methods.iter())
                .filter(|&&m| ast.funcs[m].generics.iter().all(|g| g.name.name != *name))
                .map(|&m| ast.funcs.span(m));
            for span in methods.chain(block.consts.iter().map(|&c| ast.consts.span(c))) {
                members.entry(span.source.identifier()).or_default().push(Member {
                    start: span.start_offset,
                    end: span.start_offset + span.length,
                    block,
                });
            }
        }
    }
    for of_file in members.values_mut() {
        of_file.sort_by_key(|m| (m.start, m.end));
    }
    members
}

/// Whether two types' arguments are written the same.
fn same_args(ast: &Ast, a: &[Id<TypeExpr>], b: &[Id<TypeExpr>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(&a, &b)| ast.type_text(a) == ast.type_text(b))
}
