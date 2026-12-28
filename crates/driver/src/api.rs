//! `som api`: what a program or library lets others use, one line each, with what each
//! function giving a `T!` fails with spelled out, worked out or not, and what it
//! `@require`s, `@contract`s and `@effect`s. Kept next to the code, a change to it shows in
//! review, even one made deep inside that no signature shows. All of it is public, so no
//! line says `pub`.

use som_ast::{
    Alias, Ast, BinOp, Bound, BoundOn, Const, Effect, EffectChange, Expr, Field, Func, Generic, Id,
    Item, Struct, Trait, VariantKind, VariantValue, Visibility, Where,
};
use som_base::{Source, Span};
use som_resolve::{DefId, DefKind, ImplDef, Names, written_type};
use som_typeck::Typed;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// The `pub` items of the modules loaded from `root`, a file or a directory, in the order
/// they're written: each module's after a line naming it.
pub fn api(ast: &Ast, names: &Names, typed: &Typed, root: &Path) -> String {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let impls: HashMap<(som_ast::ModuleId, usize), &ImplDef> = (names.impls.iter())
        .map(|def| ((def.module, def.item), def))
        .collect();
    let mut out = String::new();
    for (module_id, module) in ast.modules.iter_with_ids() {
        let path = module
            .path
            .canonicalize()
            .unwrap_or_else(|_| module.path.clone());
        if !path.starts_with(&root) && !root.starts_with(&path) {
            continue;
        }
        // A C header's: what it declares is C's, and differs with what's installed.
        if !module.files.is_empty() && module.files.iter().all(|f| crate::headers::is_imported(f)) {
            continue;
        }
        let mut lines = Vec::new();
        for (at, item) in module.items.iter().enumerate() {
            match item {
                Item::Func(f) if public(ast, *f) && !from_header(ast.funcs.span(*f)) => {
                    lines.push(func_line(ast, names, typed, *f, &[]))
                }
                Item::Struct(s)
                    if ast.structs[*s].visibility == Visibility::Public
                        && !from_header(ast.structs.span(*s)) =>
                {
                    lines.push(struct_line(ast, names, *s));
                    lines.extend(attribute_line(ast, typed, names, *s));
                    lines.extend(attribute_impl_lines(ast, names, typed, *s));
                }
                Item::Trait(t) if ast.traits[*t].visibility == Visibility::Public => {
                    lines.push(trait_text(ast, names, typed, *t));
                    if let Some(on) = ast.traits[*t].attribute_on {
                        lines.push(format!("attribute {}{}", ast.traits[*t].name, targets_text(on)));
                    }
                    // A marker, `Copy`, has nothing to call through an `any`.
                    let callable = !ast.traits[*t].methods.is_empty();
                    if callable && typed.can_be_any(names.trait_def(*t)) {
                        let tr = &ast.traits[*t];
                        lines.push(format!("any {}{}", tr.name, param_names(&tr.generics)));
                    }
                }
                Item::Alias(alias) if alias.visibility == Visibility::Public => {
                    lines.push(alias_line(ast, names, alias));
                }
                Item::Use(used) if used.public => {
                    let all = if used.all.is_some() { "::*" } else { "" };
                    let alias = used.alias.as_ref().map_or(String::new(), |a| format!(" as {}", a.name));
                    lines.push(format!("use {}{all}{alias}", used.path));
                }
                Item::Const(c)
                    if ast.consts[*c].visibility == Visibility::Public
                        && !from_header(ast.consts.span(*c)) =>
                {
                    lines.push(const_line(ast, names, typed, *c));
                }
                Item::Impl(block) => {
                    // What an `@for` over an attribute gives is listed for each type marked with
                    // it, not as the template it's written as.
                    if let Some(def) = impls.get(&(module_id, at))
                        && def.attribute.is_none()
                        && def.trait_.is_some()
                        && seen_outside(ast, names, def.trait_)
                        && seen_outside(ast, names, def.owner)
                    {
                        lines.push(impl_line(ast, block));
                    }
                    let consts = (block.consts.iter())
                        .filter(|&&c| ast.consts[c].visibility == Visibility::Public)
                        .map(|&c| format!("    {}", const_line(ast, names, typed, c)));
                    // `pub use Vec3::{mix, clamp}`: each method it takes, a line of its own.
                    let uses = (block.uses.iter()).flat_map(|used| {
                        (used.names.iter())
                            .map(move |n| format!("    use {}::{}", used.from, n.name))
                    });
                    let methods: Vec<String> = (consts.chain(uses).chain(
                        (block.methods.iter())
                            .filter(|&&m| public(ast, m) && *ast.funcs[m].name.name != *som_lang::ATTRIBUTE_NEW)
                            .map(|&m| {
                                format!("    {}", func_line(ast, names, typed, m, &block.generics))
                            }),
                    ))
                    .collect();
                    if !methods.is_empty() {
                        let target = match &block.trait_ {
                            Some(_) => format!(
                                "{} for {}",
                                trait_ref(ast, block),
                                target_text(ast, block)
                            ),
                            None => target_text(ast, block),
                        };
                        lines.push(format!(
                            "impl {target}{} {{\n{}\n}}",
                            wheres_text(ast, &block.wheres),
                            methods.join("\n")
                        ));
                    }
                }
                _ => {}
            }
        }
        if lines.is_empty() {
            continue;
        }
        if !module.name.is_empty() {
            out.push_str(&format!("mod {}\n", module.name));
        }
        for line in lines {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

/// Whether what `def` names can be seen from outside its module: a `pub` struct or trait, or a
/// built-in type. `None`, the parameter a blanket implementation is for, is any type.
fn seen_outside(ast: &Ast, names: &Names, def: Option<DefId>) -> bool {
    let Some(def) = def else { return true };
    match names.def(def).kind {
        DefKind::Struct(s) => ast.structs[s].visibility == Visibility::Public,
        DefKind::Trait(t) => ast.traits[t].visibility == Visibility::Public,
        _ => true,
    }
}

/// `impl Eq for Point`, `impl Iterator<Item = u64> for Fib`, `impl Speak for Door<Open>`: a type
/// has a trait, with what it needs of its parameters for it.
fn impl_line(ast: &Ast, block: &som_ast::Impl) -> String {
    let target = target_text(ast, block);
    format!(
        "impl {} for {target}{}",
        trait_ref(ast, block),
        wheres_text(ast, &block.wheres)
    )
}

/// `Eq`, `Iterator<Item = u64>`: the trait a block implements, with the arguments it gives it.
fn trait_ref(ast: &Ast, block: &som_ast::Impl) -> String {
    let Some((trait_, args)) = &block.trait_ else {
        unreachable!("only a trait's implementation is listed as a line")
    };
    let args: Vec<String> = (args.iter().map(|&a| ast.type_text(a)))
        .chain((block.types.iter()).map(|(n, t)| format!("{} = {}", n.name, ast.type_text(*t))))
        .collect();
    match args.is_empty() {
        true => trait_.to_string(),
        false => format!("{trait_}<{}>", args.join(", ")),
    }
}

/// ` where T is Hash, N: usize`, or nothing where nothing is said.
fn wheres_text(ast: &Ast, wheres: &[Generic]) -> String {
    match wheres.is_empty() {
        true => String::new(),
        false => {
            let said: Vec<String> = wheres.iter().map(|g| generic_text(ast, g)).collect();
            format!(" where {}", said.join(", "))
        }
    }
}

/// The type an impl block is for: `Door<Open>`, `Vector<N, f32>`, or `Rc` alone for every one.
fn target_text(ast: &Ast, block: &som_ast::Impl) -> String {
    if let Some(ty) = block.target_ty {
        return ast.type_text(ty);
    }
    let args: Vec<String> = block
        .target_args
        .iter()
        .map(|&a| ast.type_text(a))
        .collect();
    match block.bare || args.is_empty() {
        true => block.target.to_string(),
        false => format!("{}<{}>", block.target, args.join(", ")),
    }
}

/// `<T, N>`: the names of generic parameters, without their bounds.
fn param_names(generics: &[Generic]) -> String {
    match generics.is_empty() {
        true => String::new(),
        false => {
            let names: Vec<&str> = generics.iter().map(|g| &*g.name.name).collect();
            format!("<{}>", names.join(", "))
        }
    }
}

/// `type Vec3 = Vector<3, f32>`, `type Meters = distinct f64`.
fn alias_line(ast: &Ast, names: &Names, alias: &Alias) -> String {
    let distinct = if alias.distinct { "distinct " } else { "" };
    format!(
        "type {}{} = {distinct}{}",
        alias.name,
        generics_text(ast, &alias.generics),
        som_resolve::written_type(ast, names, alias.ty)
    )
}

/// `impl Copy for Tuple2<N0, N1, A, B>`, `impl Eq for Tuple2<N0, N1, A, B>`: what a struct
/// marked `@Copy @Eq` is given by the `@for`s over those attributes, a line each. One inside an
/// `@if` is left out where the fields don't meet what it needs.
fn attribute_impl_lines(ast: &Ast, names: &Names, typed: &Typed, s: Id<Struct>) -> Vec<String> {
    let strukt = &ast.structs[s];
    let target = format!("{}{}", strukt.name, param_names(&strukt.generics));
    let def = names.strukt(s);
    let mut lines = Vec::new();
    for &attribute in names.attributes(s) {
        for (id, given) in names.impls.iter_with_ids() {
            if given.attribute != Some(attribute) || !seen_outside(ast, names, given.trait_) {
                continue;
            }
            if given.optional && !fields_meet(typed, def, &typed.impls[id]) {
                continue;
            }
            let Item::Impl(block) = &ast.modules[given.module].items[given.item] else {
                continue;
            };
            lines.push(format!("impl {} for {target}", trait_ref(ast, block)));
        }
    }
    lines
}

/// `attribute Range(low: i32, step: i32 = 1) on Field`: what `@Range(…)` takes, all of the
/// struct's fields, and what it can be above.
fn attribute_line(ast: &Ast, typed: &Typed, names: &Names, s: Id<Struct>) -> Option<String> {
    let strukt = &ast.structs[s];
    let on = targets_text(strukt.attribute_on?);
    let fields = &typed.impls.fields.get(&names.strukt(s))?.types;
    let takes: Vec<String> = (strukt.fields.iter().zip(fields))
        .map(|(f, &ty)| {
            let ty = typed.table.display(ty, names);
            match f.default.and_then(|d| ast.default_text(d)) {
                Some(value) => format!("{}: {ty} = {value}", f.name),
                None => format!("{}: {ty}", f.name),
            }
        })
        .collect();
    let takes = match takes.is_empty() {
        true => String::new(),
        false => format!("({})", takes.join(", ")),
    };
    Some(format!("attribute {}{takes}{on}", strukt.name))
}

/// ` on Struct | Enum`.
fn targets_text(on: som_ast::AttributeTargets) -> String {
    let all = [(on.structs, "Struct"), (on.enums, "Enum"), (on.fields, "Field")];
    let named: Vec<&str> = all.into_iter().filter(|(on, _)| *on).map(|(_, name)| name).collect();
    format!(" on {}", named.join(" | "))
}

/// Whether every field of the struct `def`, written out, has what `info`, an impl inside an
/// `@if`, needs of them; those it can't see, with `@pub_fields`, aren't asked.
fn fields_meet(typed: &Typed, def: DefId, info: &som_typeck::traits::ImplInfo) -> bool {
    let Some(fields) = typed.impls.fields.get(&def) else {
        return false;
    };
    (fields.types.iter().zip(&fields.seen))
        .filter(|(_, seen)| info.seen_from.as_ref().is_none_or(|seer| seen.by(seer)))
        .all(|(&field, _)| {
            (info.fields.iter())
                .all(|&t| som_typeck::traits::field_has_trait(&typed.impls, &typed.table, t, field))
        })
}

/// Whether an item was read from a C header, `extern "c" from "stdio.h"`: C's, not the code's
/// own. Its declarations are written as som, under a banner saying so.
fn from_header(span: &Span) -> bool {
    crate::headers::is_imported(&span.source)
}

fn public(ast: &Ast, f: Id<Func>) -> bool {
    ast.funcs[f].visibility == Visibility::Public
}

/// `fn load(path: string) -> i64!(NotFound, ParseError)`.
/// `outer` are the generics of the block or trait it's in. A `self` of the type the block is
/// for is said as `self`, `&self` or `&mut self`; any other is written out, `self: Rc<Self>`.
fn func_line(ast: &Ast, names: &Names, typed: &Typed, f: Id<Func>, outer: &[Generic]) -> String {
    let func = &ast.funcs[f];
    let sig = typed.func(f);
    let params: Vec<String> = (func.params.iter().zip(&sig.params))
        .map(|(p, &t)| {
            let ty = typed.table.display(t, names);
            // `&self` is `self: &Self`, the block's type, said on the block's line.
            let written = p.ty.map(|t| ast.type_text(t));
            match (&*p.name.name, written.as_deref()) {
                ("self", Some("&mut Self")) => "&mut self".to_string(),
                ("self", Some("&Self")) => "&self".to_string(),
                ("self", Some("Self")) => "self".to_string(),
                _ => match p.default.and_then(|d| ast.default_text(d)) {
                    Some(value) => format!("{}: {ty} = {value}", p.name),
                    None => format!("{}: {ty}", p.name),
                },
            }
        })
        .collect();
    // A method's copies of its block's or trait's parameters, `Self` too, come first: the
    // block's line says them.
    let from_outside =
        |g: &Generic| &*g.name.name == "Self" || outer.iter().any(|o| o.name.name == g.name.name);
    let generics: Vec<String> = (func.written_generics())
        .skip_while(|g| from_outside(g))
        .map(|g| generic_text(ast, g))
        .collect();
    let generics = match generics.is_empty() {
        true => String::new(),
        false => format!("<{}>", generics.join(", ")),
    };
    let ret = som_typeck::failures::returns_text(typed, names, f);
    let ret = match ret.as_str() {
        _ if func.never_returns => format!(" -> {}", som_lang::Builtin::Impossible.name()),
        "()" => String::new(),
        _ => format!(" -> {ret}"),
    };
    let keyword = match (func.prop, func.writable) {
        (true, true) => "prop mut",
        (true, false) => "prop",
        _ => "fn",
    };
    // `prop len: usize`: read as a field is, so said as one.
    let mut line = match func.prop {
        true => format!(
            "{keyword} {}: {}",
            func.name,
            ret.strip_prefix(" -> ").unwrap_or("()")
        ),
        false => format!(
            "{keyword} {}{generics}({}){ret}",
            func.name,
            params.join(", ")
        ),
    };
    line.push_str(&wheres_text(ast, &func.wheres));
    for w in &func.requires {
        line.push_str(&format!(" @require {}", where_text(ast, w)));
    }
    for w in &func.ensures {
        line.push_str(&format!(" @contract {}", where_text(ast, w)));
    }
    for fact in &func.calls {
        let params: Vec<&str> = fact.params.iter().map(|p| &*p.name).collect();
        let text = where_text(ast, &fact.fact);
        line.push_str(&format!(
            " @contract {}({}) => {text}",
            fact.callee.name,
            params.join(", ")
        ));
    }
    for e in &func.effects {
        line.push_str(&format!(" {}", effect_text(ast, e)));
    }
    // `@if N >= 3 { pub prop z … }`: only the types it holds for have it.
    let when: Vec<String> = (func.when.iter())
        .filter_map(|&c| match condition(ast, c) {
            Part::Known(true) => None,
            Part::Known(false) => Some("false".into()),
            Part::Text { text, op } if func.when.len() > 1 => {
                Some(wrapped(text, op, Some(BinOp::And)))
            }
            Part::Text { text, .. } => Some(text),
        })
        .collect();
    if !when.is_empty() {
        line.push_str(&format!(" @if {}", when.join(" && ")));
    }
    line
}

/// A condition, or a part of one, as far as it's known while compiling.
enum Part {
    Known(bool),
    /// With the operator it's made with, which decides where it needs parentheses.
    Text {
        text: String,
        op: Option<BinOp>,
    },
}

/// A condition from the expressions it's made of, not the text it's written as: one
/// written out by `@for`, `i0 < N`, is `0 < N` for that copy, and what's known of it is
/// worked out, so `0 < 3 || A == Alpha::Translucent` always holds.
fn condition(ast: &Ast, id: Id<Expr>) -> Part {
    let text = |text: String| Part::Text { text, op: None };
    match &ast.exprs[id] {
        Expr::Bool(b) => Part::Known(*b),
        Expr::Int(n) => text(n.to_string()),
        Expr::Var(path) => text(path.to_string()),
        Expr::Not(inner) => match condition(ast, *inner) {
            Part::Known(b) => Part::Known(!b),
            Part::Text { text: t, op } => text(format!("!{}", wrapped(t, op, None))),
        },
        Expr::Field { object, field } => match condition(ast, *object) {
            Part::Text { text: t, op } => text(format!("{}.{}", wrapped(t, op, None), field.name)),
            Part::Known(b) => text(format!("{b}.{}", field.name)),
        },
        Expr::Binary { op, lhs, rhs } => {
            let (op, left, right) = (*op, *lhs, *rhs);
            let (lhs, rhs) = (condition(ast, left), condition(ast, right));
            match (op, &lhs, &rhs) {
                (BinOp::And, Part::Known(false), _) | (BinOp::And, _, Part::Known(false)) => {
                    return Part::Known(false);
                }
                (BinOp::Or, Part::Known(true), _) | (BinOp::Or, _, Part::Known(true)) => {
                    return Part::Known(true);
                }
                (BinOp::And, Part::Known(true), _) | (BinOp::Or, Part::Known(false), _) => {
                    return rhs;
                }
                (BinOp::And, _, Part::Known(true)) | (BinOp::Or, _, Part::Known(false)) => {
                    return lhs;
                }
                _ => {}
            }
            if let (Expr::Int(a), Expr::Int(b)) = (&ast.exprs[left], &ast.exprs[right]) {
                let known = match op {
                    BinOp::LessThan => Some(a < b),
                    BinOp::LessThanOrEqual => Some(a <= b),
                    BinOp::GreaterThan => Some(a > b),
                    BinOp::GreaterThanOrEqual => Some(a >= b),
                    BinOp::Equals => Some(a == b),
                    BinOp::NotEquals => Some(a != b),
                    _ => None,
                };
                if let Some(known) = known {
                    return Part::Known(known);
                }
            }
            let side = |part: Part| match part {
                Part::Known(b) => b.to_string(),
                Part::Text { text, op: inner } => wrapped(text, inner, Some(op)),
            };
            let symbol = match op {
                BinOp::And => "&&",
                BinOp::Or => "||",
                _ => op.symbol(),
            };
            Part::Text {
                text: format!("{} {symbol} {}", side(lhs), side(rhs)),
                op: Some(op),
            }
        }
        _ => {
            let written = ast.exprs.span(id).get_text();
            Part::Text {
                text: written.split_whitespace().collect::<Vec<_>>().join(" "),
                op: Some(BinOp::Or),
            }
        }
    }
}

/// `text`, made with `op`, as a part of one made with `outer`. Comparisons and arithmetic
/// go inside `&&` and `||` as they are; a `||` inside a `&&`, or the other way round, and
/// anything made with an operator under `!` or `.`, go in parentheses.
fn wrapped(text: String, op: Option<BinOp>, outer: Option<BinOp>) -> String {
    let logic = |op: BinOp| matches!(op, BinOp::And | BinOp::Or);
    match (op, outer) {
        (None, _) => text,
        (Some(op), Some(outer)) if !logic(op) && logic(outer) => text,
        (Some(op), Some(outer)) if op == outer && logic(op) => text,
        _ => format!("({text})"),
    }
}

/// `T`, `T is Hash + Eq`, `N: usize`, `F is fn(&T) -> bool`: a generic parameter as written.
fn generic_text(ast: &Ast, g: &Generic) -> String {
    let name = &g.name.name;
    if let Some(ty) = g.ty {
        return format!("{name}: {}", ast.type_text(ty));
    }
    if let Some(signature) = g.signature {
        return format!("{name} is {}", ast.type_text(signature));
    }
    let bounds: Vec<String> = g.bounds.iter().map(|b| bound_text(ast, b)).collect();
    match bounds.is_empty() {
        true => name.to_string(),
        false => format!("{name} is {}", bounds.join(" + ")),
    }
}

/// `Hash`, `@fields Eq`, `Iterator<Item = T>`.
fn bound_text(ast: &Ast, bound: &Bound) -> String {
    let on = match bound.on {
        BoundOn::Type => "",
        BoundOn::Fields => "@fields ",
        BoundOn::PubFields => "@pub_fields ",
    };
    let args = (bound.args.iter().map(|&a| ast.type_text(a)))
        .chain(
            bound
                .assoc
                .iter()
                .map(|(n, t)| format!("{} = {}", n.name, ast.type_text(*t))),
        )
        .collect::<Vec<_>>();
    match args.is_empty() {
        true => format!("{on}{}", bound.trait_),
        false => format!("{on}{}<{}>", bound.trait_, args.join(", ")),
    }
}

/// What a condition says, as written, on one line: `.len < .capacity`. Its message, `"room to
/// push"`, isn't part of it: rewording one changes nothing that uses it.
fn where_text(ast: &Ast, w: &Where) -> String {
    let condition = ast.exprs.span(w.condition).get_text();
    condition.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `@effect .len += 1`, or `@unchanged .len` for a property left as it was.
fn effect_text(ast: &Ast, e: &Effect) -> String {
    let prop = &e.prop.name;
    let expr = |id| {
        let text = ast.exprs.span(id).get_text();
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    match e.change {
        EffectChange::Elements => "@unchanged each".to_string(),
        EffectChange::Add(0) => format!("@unchanged .{prop}"),
        EffectChange::Add(n) if n < 0 => format!("@effect .{prop} -= {}", -n),
        EffectChange::Add(n) => format!("@effect .{prop} += {n}"),
        EffectChange::Set(n) => format!("@effect .{prop} = {n}"),
        EffectChange::Is(b) => format!("@effect .{prop} = {b}"),
        EffectChange::AtLeast(n) => format!("@effect .{prop} += {n} or more"),
        EffectChange::SetTo(id) => format!("@effect .{prop} = {}", expr(id)),
        EffectChange::AddBy(id) => format!("@effect .{prop} += {}", expr(id)),
    }
}

/// `<T is Eq, N: usize>`, or nothing without generics.
fn generics_text(ast: &Ast, generics: &[Generic]) -> String {
    match generics.is_empty() {
        true => String::new(),
        false => {
            let generics: Vec<String> = generics.iter().map(|g| generic_text(ast, g)).collect();
            format!("<{}>", generics.join(", "))
        }
    }
}

/// `struct Point { x: f32, y: f32, .. }`, `..` for fields kept private, and
/// `enum Shape { Circle(f32), Rect { w: f32, h: f32 }, Empty }`.
fn struct_line(ast: &Ast, names: &Names, s: Id<Struct>) -> String {
    let owner = names.strukt(s);
    // A fact is kept as a function nothing can name, its body the condition.
    let fact = |def: DefId| match names.def(def).kind {
        DefKind::Func(f) => (ast.funcs[f].body).map(|body| {
            let text = ast.exprs.span(body).get_text();
            format!(
                " @contract {}",
                text.split_whitespace().collect::<Vec<_>>().join(" ")
            )
        }),
        _ => None,
    };
    let facts: String = (0..)
        .map_while(|i| {
            let name = format!("{}{i}", som_lang::Builtin::Contract.name());
            names.props(owner, &name).first().copied()
        })
        .filter_map(fact)
        .collect();
    let line = struct_body(ast, names, s, owner, &fact);
    format!("{line}{facts}")
}

/// `struct Point { x: f32, y: f32, .. }` or an enum, each variant with its facts.
fn struct_body(
    ast: &Ast,
    names: &Names,
    s: Id<Struct>,
    owner: DefId,
    fact: &dyn Fn(DefId) -> Option<String>,
) -> String {
    let strukt = &ast.structs[s];
    let generics = generics_text(ast, &strukt.generics);
    if let Some(variants) = &strukt.variants {
        let variants: Vec<String> = variants
            .iter()
            .map(|v| {
                let facts: String = (0..)
                    .map_while(|i| names.method(owner, &v.fact_name(i)))
                    .filter_map(fact)
                    .collect();
                let shown = match v.kind {
                    VariantKind::Unit => v.name.to_string(),
                    VariantKind::Tuple => {
                        // `Jump(address: u16)`: with its fields' names, if they have them.
                        let types: Vec<String> = (v.fields.iter())
                            .map(|f| match v.named_by_position() {
                                true => format!("{}: {}", f.name, written_type(ast, names, f.ty)),
                                false => written_type(ast, names, f.ty),
                            })
                            .collect();
                        format!("{}({})", v.name, types.join(", "))
                    }
                    VariantKind::Named => {
                        format!("{} {{ {} }}", v.name, named_fields(ast, names, &v.fields))
                    }
                };
                let value = match v.value {
                    Some(VariantValue::Number(n)) => format!(" = {n}"),
                    Some(VariantValue::Given(value)) => {
                        format!(" = {}", ast.exprs.span(value).get_text())
                    }
                    None => String::new(),
                };
                format!("{shown}{value}{facts}")
            })
            .collect();
        let values = match strukt.value_ty {
            Some(ty) => format!(": {}", written_type(ast, names, ty)),
            None => String::new(),
        };
        return match variants.is_empty() {
            true => format!("enum {}{generics}{values}", strukt.name),
            false => format!(
                "enum {}{generics}{values} {{ {} }}",
                strukt.name,
                variants.join(", ")
            ),
        };
    }
    let shown: Vec<&Field> = (strukt.fields.iter())
        .filter(|f| f.visibility == Visibility::Public)
        .collect();
    if shown.is_empty() && strukt.fields.is_empty() || strukt.handle {
        return format!("struct {}{generics}", strukt.name);
    }
    let mut fields: Vec<String> = shown
        .iter()
        .map(|f| match default_text(ast, f) {
            Some(value) => format!("{}: {} = {value}", f.name, written_type(ast, names, f.ty)),
            None => format!("{}: {}", f.name, written_type(ast, names, f.ty)),
        })
        .collect();
    // `..` for fields it can't see; `.. = …` if they all have defaults, so it can make one.
    let hidden: Vec<&Field> = (strukt.fields.iter())
        .filter(|f| f.visibility != Visibility::Public)
        .collect();
    if !hidden.is_empty() {
        fields.push(match hidden.iter().all(|f| f.default.is_some()) {
            true => ".. = …".into(),
            false => "..".into(),
        });
    }
    format!(
        "struct {}{generics} {{ {} }}",
        strukt.name,
        fields.join(", ")
    )
}

/// `""` of `about: string = ""`: a field's default, as written, on one line.
fn default_text(ast: &Ast, field: &Field) -> Option<String> {
    ast.default_text(field.default?)
}

/// `w: f32, h: f32`: the fields of an enum's variant, which are as visible as the enum, with their
/// defaults, `at: string = "main"`.
fn named_fields(ast: &Ast, names: &Names, fields: &[Field]) -> String {
    let fields: Vec<String> = (fields.iter())
        .map(|f| match default_text(ast, f) {
            Some(value) => format!("{}: {} = {value}", f.name, written_type(ast, names, f.ty)),
            None => format!("{}: {}", f.name, written_type(ast, names, f.ty)),
        })
        .collect();
    fields.join(", ")
}

/// A trait and its methods, the way an `impl` block is written:
/// `trait Iterator: Super {` with `type Item` and the methods indented under it.
fn trait_text(ast: &Ast, names: &Names, typed: &Typed, t: Id<Trait>) -> String {
    let tr = &ast.traits[t];
    let supers: Vec<String> = tr.supers.iter().map(|s| s.to_string()).collect();
    let supers = match supers.is_empty() {
        true => String::new(),
        false => format!(": {}", supers.join(" + ")),
    };
    let mut members: Vec<String> = (tr.types.iter())
        .map(|a| format!("    type {}", a.name))
        .collect();
    members.extend(
        (tr.aliases.iter()).map(|a| format!("    type {} = {}", a.name, ast.type_text(a.ty))),
    );
    // ` = …` for one with a body, which what implements the trait needn't write.
    members.extend((tr.methods.iter()).map(|&m| {
        let default = if ast.funcs[m].body.is_some() {
            " = …"
        } else {
            ""
        };
        // `pub fn` in a trait: called on values too, `x.next()`.
        let on_values = if ast.funcs[m].on_values { "pub " } else { "" };
        format!(
            "    {on_values}{}{default}",
            func_line(ast, names, typed, m, &tr.generics)
        )
    }));
    let head = format!(
        "trait {}{}{supers}",
        tr.name,
        generics_text(ast, &tr.generics)
    );
    match members.is_empty() {
        true => head,
        false => format!("{head} {{\n{}\n}}", members.join("\n")),
    }
}

/// `const MAX_LEN: usize = 64`: its type and its value, as written on one line, or a long one
/// by its fingerprint. A dependent can see the value while compiling, in a type
/// (`[u8; MAX_LEN]`) or an `@if`.
fn const_line(ast: &Ast, names: &Names, typed: &Typed, c: Id<Const>) -> String {
    let c = &ast.consts[c];
    let ty = match c.ty {
        Some(ty) => ast.type_text(ty),
        None => typed.table.display(typed.expr(c.value), names),
    };
    let value = ast.exprs.span(c.value).get_text();
    let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
    // A long one, a table, by a fingerprint of it: any change to it still shows.
    let value = match value.chars().count() > LONGEST_VALUE {
        true => format!("… ({:016x})", fnv(FNV_OFFSET, value.as_bytes())),
        false => value,
    };
    format!("const {}: {ty} = {value}", c.name)
}

/// The longest a constant's value is shown as written.
const LONGEST_VALUE: usize = 60;

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a, which gives the same hash on every system and version, as Rust's own hasher
/// doesn't promise to.
fn fnv(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME);
    }
    hash
}

/// A hash of what `source` says as code: its tokens, none of its whitespace or comments, so
/// reformatting it or writing about it doesn't change it.
fn fingerprint(source: &Arc<Source>) -> String {
    let mut hash = FNV_OFFSET;
    for token in som_lexer::lex(source.clone()) {
        if !token.kind.is_trivia() {
            hash = fnv(fnv(hash, token.text.as_bytes()), &[0]);
        }
    }
    format!("{hash:016x}")
}

/// The files of the program at `root`, a file or a directory, each as its name from `root`
/// and a fingerprint of its code, by name. The declarations written from C headers are C's,
/// not the code's, so they aren't here.
pub fn sources(ast: &Ast, root: &Path) -> Vec<(String, String)> {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut found: Vec<(String, String)> = Vec::new();
    for module in &ast.modules {
        for source in &module.files {
            let path = Path::new(source.identifier());
            let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
            if !path.starts_with(&root) || crate::headers::is_imported(source) {
                continue;
            }
            let name = match path.strip_prefix(&root) {
                Ok(name) if !name.as_os_str().is_empty() => name.to_path_buf(),
                _ => path
                    .file_name()
                    .map(Into::into)
                    .unwrap_or_else(|| path.clone()),
            };
            let name = name.to_string_lossy().replace('\\', "/");
            if !found.iter().any(|(known, _)| *known == name) {
                found.push((name, fingerprint(source)));
            }
        }
    }
    found.sort();
    found
}
