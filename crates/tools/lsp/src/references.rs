//! Where each symbol is named in a program: its definition, and every use. Finding
//! references, highlighting a symbol's other uses, and renaming are all built on this.

use std::collections::HashSet;

use som_ast::{Expr, Item, Path, Pattern, PatternFields, TypeExpr};
use som_base::Span;
use som_driver::Analysis;
use som_resolve::{DefId, DefKind};

use crate::types::struct_of;

/// Something a name can name: a definition, or a field, by its struct or enum variant and
/// index, which isn't a definition of its own.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Symbol {
    Def(DefId),
    Field(DefId, usize),
}

#[derive(Clone, Debug)]
pub struct Occurrence {
    pub symbol: Symbol,
    pub span: Span,
    /// Where it's defined, rather than used.
    pub definition: bool,
    /// `Point { x }`: the field `x` given the variable `x`, both named once.
    pub shorthand: bool,
    /// A field used by its position rather than named: `v` in `Set(a, v) =>`, `2` in
    /// `Set(1, 2)`. Found, but not renamed.
    pub positional: bool,
}

/// The type `path` names `def` by, `Header` in `Header::Host` or `List` in `List::new`, and where.
fn owner_named<'p>(a: &Analysis, path: &'p Path, def: DefId) -> Option<(DefId, &'p Span)> {
    let names = &a.names;
    let owner = match names.def(def).kind {
        DefKind::Variant { strukt, .. } => names.strukt(strukt),
        DefKind::Func(f) => names.impls[names.impl_of(f)?].owner?,
        DefKind::Const(c) => names.const_owner(c)?,
        _ => return None,
    };
    let [.., named, _] = &path.segments[..] else {
        return None;
    };
    Some((owner, &named.span))
}

/// Every place a symbol is named in `a`'s program, each once. Only where the text there is
/// the symbol's own name: not `Self` for a struct, or code the compiler wrote.
pub fn occurrences(a: &Analysis) -> Vec<Occurrence> {
    let (ast, names, typed) = (&a.ast, &a.names, &a.typed);
    let mut found = Vec::new();
    let mut positional = Vec::new();
    let mut add = |symbol: Symbol, span: &Span, definition: bool, shorthand: bool| {
        found.push(Occurrence {
            symbol,
            span: span.clone(),
            definition,
            shorthand,
            positional: false,
        });
    };
    // Added last, so a name used as a field, like `a` in `Set(a, v)`, is first itself.
    let mut add_positional = |symbol: Symbol, span: &Span| {
        positional.push(Occurrence {
            symbol,
            span: span.clone(),
            definition: false,
            shorthand: false,
            positional: true,
        });
    };

    for (id, def) in names.defs.iter_with_ids() {
        add(Symbol::Def(id), &def.span, true, false);
    }
    for (s, strukt) in ast.structs.iter() {
        if strukt.variants.is_none() {
            let def = names.strukt(s);
            for (i, field) in strukt.fields.iter().enumerate() {
                add(Symbol::Field(def, i), &field.name.span, true, false);
            }
        }
        for (variant, def) in strukt.variants().iter().zip(names.variants(s)) {
            for (i, field) in variant.fields.iter().enumerate() {
                add(Symbol::Field(*def, i), &field.name.span, true, false);
            }
        }
    }

    for (id, expr) in ast.exprs.iter() {
        match expr {
            Expr::Var(path) => {
                if let (Some(def), Some(last)) = (names.expr(id), path.segments.last()) {
                    add(Symbol::Def(def), &last.span, false, false);
                    if let Some((owner, at)) = owner_named(a, path, def) {
                        add(Symbol::Def(owner), at, false, false);
                    }
                }
            }
            Expr::Call { callee, args, .. } => {
                let def = typed.callee(id, names).or_else(|| names.expr(id));
                if let (Some(def), Some(last)) = (def, callee.segments.last()) {
                    // `@one()`, called while compiling.
                    add(Symbol::Def(def), &after_at(&last.span), false, false);
                    if let Some((owner, at)) = owner_named(a, callee, def) {
                        add(Symbol::Def(owner), at, false, false);
                    }
                }
                // `Set(1, 2)`: each argument is the variant's field in its place.
                if let Some(def) = def
                    && let DefKind::Variant { .. } = names.def(def).kind
                {
                    for (i, arg) in args.iter().enumerate() {
                        add_positional(Symbol::Field(def, i), ast.exprs.span(*arg));
                    }
                }
            }
            Expr::Construct { ty, fields, .. } => {
                let Some(def) = names.expr(id) else { continue };
                if let Some(last) = ty.segments.last() {
                    add(Symbol::Def(def), &last.span, false, false);
                }
                if let Some((owner, at)) = owner_named(a, ty, def) {
                    add(Symbol::Def(owner), at, false, false);
                }
                let declared = match names.def(def).kind {
                    DefKind::Struct(s) => &ast.structs[s].fields,
                    DefKind::Variant { strukt, index } => &ast.structs[strukt].variants()[index].fields,
                    _ => continue,
                };
                for (name, value) in fields {
                    if let Some(i) = declared.iter().position(|f| f.name.name == name.name) {
                        // `Point { x }`: the field and the variable it's given, named once.
                        let shorthand =
                            ast.exprs.span(*value).start_offset == name.span.start_offset;
                        add(Symbol::Field(def, i), &name.span, false, shorthand);
                    }
                }
            }
            Expr::MethodCall { method, .. } => {
                if let Some(def) = typed.method(id) {
                    add(Symbol::Def(def), &method.span, false, false);
                }
            }
            Expr::Field { object, field } => {
                if let Some(def) = typed.method(id) {
                    // A property, `list.len`.
                    add(Symbol::Def(def), &field.span, false, false);
                } else if let (Some(i), Some(owner)) =
                    (typed.field(id), struct_of(a, typed.expr(*object)))
                {
                    add(Symbol::Field(owner, i), &field.span, false, false);
                }
            }
            _ => {}
        }
    }
    for (id, ty) in ast.types.iter() {
        if let TypeExpr::Named { path, .. } = ty
            && let (Some(def), Some(last)) = (names.ty(id), path.segments.last())
        {
            add(Symbol::Def(def), &last.span, false, false);
        }
    }
    for (id, pattern) in ast.patterns.iter() {
        let name = match pattern {
            Pattern::Variant { path, .. } => path.name(),
            // `Empty`, a bare name that's a variant.
            Pattern::Binding { name, .. } => name,
            _ => continue,
        };
        // A bare `Circle(r)` is found from the type matched, so only the checker knows it.
        let variant = typed.pattern(id).and_then(|info| {
            Some(names.variants(info.strukt?)[info.variant?])
        });
        let def = match pattern {
            Pattern::Binding { .. } => variant,
            _ => names.pattern(id).or(variant),
        };
        let Some(def) = def else { continue };
        add(Symbol::Def(def), &name.span, false, false);
        if let Pattern::Variant { path, .. } = pattern
            && let Some((owner, at)) = owner_named(a, path, def)
        {
            add(Symbol::Def(owner), at, false, false);
        }
        let (Pattern::Variant { fields, .. }, &DefKind::Variant { strukt, index }) =
            (pattern, &names.def(def).kind)
        else {
            continue;
        };
        let declared = &ast.structs[strukt].variants()[index].fields;
        match fields {
            PatternFields::Unit => {}
            // `Set(a, v)`: each pattern is the field it matches.
            PatternFields::Tuple(patterns) => {
                let matched = typed.pattern(id).map(|info| info.fields.as_slice());
                for (k, &sub) in patterns.iter().enumerate() {
                    let i = matched.and_then(|m| m.get(k).copied()).unwrap_or(k);
                    if !matches!(ast.patterns[sub], Pattern::Wildcard) {
                        add_positional(Symbol::Field(def, i), ast.patterns.span(sub));
                    }
                }
            }
            PatternFields::Named { fields, .. } => {
                for (name, sub) in fields {
                    if let Some(i) = declared.iter().position(|f| f.name.name == name.name) {
                        let shorthand =
                            ast.patterns.span(*sub).start_offset == name.span.start_offset;
                        add(Symbol::Field(def, i), &name.span, false, shorthand);
                    }
                }
            }
        }
    }
    // `impl Hash for Point`: the trait and the type.
    let blocks = (names.impls.iter()).filter_map(|info| match &ast.modules[info.module].items[info.item] {
        Item::Impl(block) => Some((block, info)),
        _ => None,
    });
    for (block, info) in blocks {
        if block.target_ty.is_none()
            && let (Some(owner), Some(last)) = (info.owner, block.target.segments.last())
        {
            add(Symbol::Def(owner), &last.span, false, false);
        }
        if let (Some((path, _)), Some(trait_)) = (&block.trait_, info.trait_)
            && let Some(last) = path.segments.last()
        {
            add(Symbol::Def(trait_), &last.span, false, false);
        }
        // `@for T in @Eq`: the attribute.
        if let (Some(name), Some(attribute)) = (&block.attribute, info.attribute) {
            add(Symbol::Def(attribute), &after_at(&name.span), false, false);
        }
    }
    // `@Copy` above a struct or enum, `@Range(0, 10)` above a field: the attribute, by its name
    // after the `@`.
    for (s, strukt) in ast.structs.iter() {
        let own = strukt.attributes.iter().map(|a| (a, names.attributes(s)));
        let fields = (strukt.fields.iter().flat_map(|f| &f.attributes)).map(|a| (a, names.field_attributes(s)));
        for (attribute, defs) in own.chain(fields) {
            let name = &attribute.name;
            if let Some(&def) = defs.iter().find(|&&d| names.def(d).name == name.name) {
                add(Symbol::Def(def), &after_at(&name.span), false, false);
            }
        }
    }

    found.append(&mut positional);
    let mut seen = HashSet::new();
    found.retain(|o| {
        let name = name_of(a, o.symbol);
        o.span.length > 0
            && !o.span.source.identifier().starts_with('<')
            && (o.positional || *o.span.get_text() == *name)
            && seen.insert((
                o.symbol,
                o.span.source.identifier().to_string(),
                o.span.start_offset,
            ))
    });
    found
}

/// `Copy` in `@Copy`, `one` in `@one()`: what's named, without the `@` in front.
fn after_at(span: &Span) -> Span {
    match span.get_text().starts_with('@') {
        true => Span::from_range(span.start_offset + 1..span.start_offset + span.length, span.source.clone()),
        false => span.clone(),
    }
}

pub fn name_of(a: &Analysis, symbol: Symbol) -> String {
    match symbol {
        Symbol::Def(def) => a.names.def(def).name.to_string(),
        Symbol::Field(owner, i) => match a.names.def(owner).kind {
            DefKind::Struct(s) => (a.ast.structs[s].fields.get(i))
                .map(|f| f.name.name.to_string())
                .unwrap_or_default(),
            DefKind::Variant { strukt, index } => (a.ast.structs[strukt].variants())
                .get(index)
                .and_then(|v| v.fields.get(i))
                .map(|f| f.name.name.to_string())
                .unwrap_or_default(),
            _ => String::new(),
        },
    }
}

pub fn symbol_at(occurrences: &[Occurrence], file: &str, offset: usize) -> Option<Symbol> {
    occurrences
        .iter()
        .find(|o| {
            o.span.source.identifier() == file
                && (o.span.start_offset..=o.span.start_offset + o.span.length).contains(&offset)
        })
        .map(|o| o.symbol)
}

/// `symbol` and what has to keep its name with it: a trait's method and every
/// implementation of it, from whichever of them.
pub fn family(a: &Analysis, symbol: Symbol) -> Vec<Symbol> {
    let (ast, names) = (&a.ast, &a.names);
    let Symbol::Def(def) = symbol else {
        return vec![symbol];
    };
    let DefKind::Func(f) = names.def(def).kind else {
        return vec![symbol];
    };
    let trait_ = match names.impl_of(f) {
        Some(i) => names.impls[i].trait_,
        None => (ast.traits.iter())
            .find(|(_, t)| t.methods.contains(&f))
            .map(|(t, _)| names.trait_def(t)),
    };
    let Some(trait_) = trait_ else {
        return vec![symbol];
    };
    let name = &ast.funcs[f].name.name;
    (ast.funcs.iter())
        .filter(|(g, func)| {
            func.name.name == *name
                && match names.impl_of(*g) {
                    Some(i) => names.impls[i].trait_ == Some(trait_),
                    None => matches!(names.def(trait_).kind,
                        DefKind::Trait(t) if ast.traits[t].methods.contains(g)),
                }
        })
        .map(|(g, _)| Symbol::Def(names.func(g)))
        .collect()
}
