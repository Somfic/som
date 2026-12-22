//! `@for c in @columns("a.csv") { … }` among items, fields, variants and members: what it goes
//! through decides what there is to check, and has to be checked and run itself. So the program
//! is loaded without the copies, what each `@for` goes through is worked out in it, and it's
//! loaded again with that known (`som_ast::Ast::elements`), until every `@for` is written out:
//! one inside another's body is only there once the other is.
//!
//! Without the copies the program can have errors, wherever it uses what they make. Only those
//! in what an `@for`'s list runs matter here.

use som_ast::{Ast, Element, LoopAt};
use som_base::Span;
use som_mir::{Const, ConstKind, Mir, Ty};
use som_typeck::{TypeCall, TypeError};
use std::collections::HashMap;

use crate::load::LoadError;
use crate::pipeline::{Stuck, mentions_unknown, work_out, work_out_calls};
use crate::toolchain::Toolchain;
use crate::{Error, Session, libraries};

/// What each `@for` goes through, as far as it's worked out.
pub(crate) type Elements = HashMap<LoopAt, Vec<Element>>;

/// The program `load` loads, given what its `@for`s go through, with all of them written out.
/// `library` is what it's loaded after.
pub(crate) fn written_out(
    library: Option<&Session>,
    toolchain: &Toolchain,
    load: impl Fn(&Elements) -> (Ast, Vec<LoadError>),
) -> (Ast, Vec<LoadError>) {
    let mut elements = Elements::new();
    loop {
        let (ast, mut errors) = load(&elements);
        if !errors.is_empty() || ast.loops.iter().all(|l| l.written) {
            return (ast, errors);
        }
        match work_out_lists(ast.clone(), library, toolchain) {
            Ok(found) => elements.extend(found),
            Err(found) => {
                errors.extend(found.into_iter().map(|e| LoadError::Loop(Box::new(e))));
                return (ast, errors);
            }
        }
    }
}

/// What each `@for` of `ast` not written out yet goes through.
fn work_out_lists(
    mut ast: Ast,
    library: Option<&Session>,
    toolchain: &Toolchain,
) -> Result<Elements, Vec<Error>> {
    // The files of the C libraries, to call what's in them.
    let _ = libraries::check(&mut ast, toolchain);
    ast.settle_enum_value_params(library.map_or(0, |_| ast.unit));
    let (resolved, unresolved) = match library {
        Some(library) => som_resolve::resolve_unit_after(&ast, &library.resolved),
        None => som_resolve::resolve_unit(&ast),
    };
    let names = &resolved.names;
    let pointer_bytes = toolchain.target.pointer_bytes();
    let mut errors: Vec<Error> = unresolved.into_iter().map(Error::Resolve).collect();
    let resolve_errors = errors.len();
    let mut elements = Elements::new();
    let mut known = som_typeck::ConstValues::default();
    let mut waiting: Vec<TypeCall> = Vec::new();
    // Rounds, as `typecheck_unit_rounds` has them, going on past errors.
    loop {
        let checked = match library {
            Some(library) => som_typeck::check_after(&ast, names, &known, &library.typeck),
            None => som_typeck::check_with(&ast, names, &known),
        };
        errors.truncate(resolve_errors);
        errors.extend(checked.errors.into_iter().map(Error::Type));
        let broken: Vec<Span> = errors.iter().map(place).collect();
        let typed = &checked.typed;

        let mut met: Vec<usize> = Vec::new();
        let mut found: Vec<TypeCall> = Vec::new();
        let mut progress = false;
        for l in ast.loops.iter().filter(|l| !l.written) {
            if elements.contains_key(&l.at) {
                continue;
            }
            let lowered =
                som_lower::lower_inits_around(&ast, names, typed, &[l.list], &broken);
            let (mut mir, inits) = match lowered {
                Ok(lowered) => lowered,
                Err(errors) => {
                    met.extend(errors);
                    continue;
                }
            };
            mir.pointer_bytes = pointer_bytes;
            if mentions_unknown(&mir) {
                found.extend(mir.types.unknown_calls().iter().cloned());
                continue;
            }
            let borrows = som_borrowcheck::check(&mir);
            if !borrows.is_empty() {
                return Err(borrows.into_iter().map(Error::Borrow).collect());
            }
            let list = som_comptime::list(&mir, inits[0])
                .map_err(|e| e.into_iter().map(Error::Comptime).collect::<Vec<_>>())?;
            let not_a_list = |gives: String| {
                let span = ast.consts.span(l.list).clone();
                vec![Error::Load(LoadError::LoopOverOther { gives, span })]
            };
            let Some(list) = list else {
                return Err(not_a_list(mir.display_ty(mir.funcs[inits[0]].ret)));
            };
            let list = (list.iter())
                .map(|c| element(&mir, c).ok_or_else(|| not_a_list(mir.display_ty(c.ty))))
                .collect::<Result<_, _>>()?;
            elements.insert(l.at.clone(), list);
            progress = true;
        }
        if ast.loops.iter().all(|l| l.written || elements.contains_key(&l.at)) {
            return Ok(elements);
        }

        // What has to be known first: lengths of arrays, and other constants in types.
        for &c in &checked.needed {
            match work_out(&ast, names, typed, c, pointer_bytes, &mut found, &broken) {
                Ok(Some(value)) => progress |= known.consts.insert(c, value).is_none(),
                Ok(None) => {}
                // Not needed by an `@for`, or said by it if it is.
                Err(Stuck::Broken(_)) => {}
                Err(Stuck::Wrong(errors)) => return Err(errors),
            }
        }
        waiting.retain(|call| !known.calls.contains_key(call));
        let mut calls = checked.needed_calls;
        for call in waiting.iter().chain(&found) {
            if !known.calls.contains_key(call) && !calls.contains(call) {
                calls.push(call.clone());
            }
        }
        for call in &calls {
            let one = std::slice::from_ref(call);
            match work_out_calls(&ast, names, typed, one, pointer_bytes, &broken) {
                Ok((worked, more)) => {
                    progress |= !worked.is_empty();
                    known.calls.extend(worked);
                    for call in more {
                        if !calls.contains(&call) && !waiting.contains(&call) {
                            waiting.push(call);
                            progress = true;
                        }
                    }
                }
                Err(Stuck::Broken(_)) => {}
                Err(Stuck::Wrong(errors)) => return Err(errors),
            }
        }
        if progress {
            continue;
        }
        if !met.is_empty() {
            met.sort_unstable();
            met.dedup();
            let mut at = 0;
            errors.retain(|_| {
                at += 1;
                met.contains(&(at - 1))
            });
            return Err(errors);
        }
        return Err((ast.loops.iter())
            .filter(|l| !l.written && !elements.contains_key(&l.at))
            .map(|l| {
                let span = ast.consts.span(l.list).clone();
                Error::Type(TypeError::ConstCycle {
                    name: span.get_text().trim().to_string(),
                    span,
                })
            })
            .collect());
    }
}

/// Where `error` is.
fn place(error: &Error) -> Span {
    let labels = error.to_diagnostic().labels;
    (labels.iter().find(|l| l.is_primary).or(labels.first()))
        .map_or_else(|| Span::empty(som_base::Source::from_raw("").into()), |l| l.span.clone())
}

/// `value` as an `@for` writes it out: text, a number, `true` or `false`, or a struct of those.
fn element(mir: &Mir, value: &Const) -> Option<Element> {
    let text = |s: &str| Some(Element::Text(s.to_string()));
    let literal = |s: String| Some(Element::Literal(s));
    let ty = mir.types.get(value.ty);
    match (&value.kind, ty) {
        (ConstKind::Str(s), _) => text(s),
        (ConstKind::Int(n), Ty::Int(_)) => literal(n.to_string()),
        (ConstKind::Bool(b), _) => literal(b.to_string()),
        (ConstKind::Zeroed, Ty::Int(_)) => literal("0".into()),
        (ConstKind::Zeroed, Ty::Bool) => literal("false".into()),
        (ConstKind::Aggregate(parts), Ty::Struct(def, args)) => {
            let s = mir.struct_def(*def, args);
            if s.variants.is_some() {
                return None;
            }
            (s.fields.iter().zip(parts))
                .map(|((name, _), part)| Some((name.clone(), element(mir, part)?)))
                .collect::<Option<_>>()
                .map(Element::Fields)
        }
        _ => None,
    }
}
