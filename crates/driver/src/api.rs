//! `som api`: what a program or library lets others use, one line each, with what each
//! function giving a `T!` fails with spelled out, worked out or not, and what it
//! `@require`s, `@fact`s and `@effect`s. Kept next to the code, a change to it shows in
//! review, even one made deep inside that no signature shows.

use som_ast::{
    Ast, Bound, BoundOn, Const, Effect, EffectChange, Field, Func, Generic, Id, Item, Struct,
    Trait, VariantKind, Visibility, Where,
};
use som_base::{Source, Span};
use som_resolve::Names;
use som_typeck::Typed;
use std::path::Path;
use std::sync::Arc;

/// The `pub` items of the modules loaded from `root`, a file or a directory, in the order
/// they're written: each module's after a line naming it.
pub fn api(ast: &Ast, names: &Names, typed: &Typed, root: &Path) -> String {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut out = String::new();
    for module in &ast.modules {
        let path = module
            .path
            .canonicalize()
            .unwrap_or_else(|_| module.path.clone());
        if !path.starts_with(&root) && !root.starts_with(&path) {
            continue;
        }
        let mut lines = Vec::new();
        for item in &module.items {
            match item {
                Item::Func(f) if public(ast, *f) && !from_header(ast.funcs.span(*f)) => {
                    lines.push(func_line(ast, names, typed, *f))
                }
                Item::Struct(s)
                    if ast.structs[*s].visibility == Visibility::Public
                        && !from_header(ast.structs.span(*s)) =>
                {
                    lines.push(struct_line(ast, *s));
                }
                Item::Trait(t) if ast.traits[*t].visibility == Visibility::Public => {
                    lines.push(trait_text(ast, names, typed, *t));
                }
                Item::Const(c)
                    if ast.consts[*c].visibility == Visibility::Public
                        && !from_header(ast.consts.span(*c)) =>
                {
                    lines.push(const_line(ast, names, typed, *c));
                }
                Item::Impl(block) => {
                    let consts = (block.consts.iter())
                        .filter(|&&c| ast.consts[c].visibility == Visibility::Public)
                        .map(|&c| format!("    {}", const_line(ast, names, typed, c)));
                    let methods: Vec<String> = (consts.chain(
                        (block.methods.iter())
                            .filter(|&&m| public(ast, m))
                            .map(|&m| format!("    {}", func_line(ast, names, typed, m))),
                    ))
                    .collect();
                    if !methods.is_empty() {
                        let target = match &block.trait_ {
                            Some((trait_, _)) => format!("{trait_} for {}", block.target),
                            None => block.target.to_string(),
                        };
                        lines.push(format!("impl {target} {{\n{}\n}}", methods.join("\n")));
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

/// Whether an item was read from a C header, `extern "c" from "stdio.h"`: C's, not the code's
/// own. Its declarations are written as som, under a banner saying so.
fn from_header(span: &Span) -> bool {
    span.source
        .content()
        .starts_with(crate::headers::IMPORTED_BANNER)
}

fn public(ast: &Ast, f: Id<Func>) -> bool {
    ast.funcs[f].visibility == Visibility::Public
}

/// `pub fn load(path: string) -> i64!(NotFound, ParseError)`.
fn func_line(ast: &Ast, names: &Names, typed: &Typed, f: Id<Func>) -> String {
    let func = &ast.funcs[f];
    let sig = typed.func(f);
    let params: Vec<String> = (func.params.iter().zip(&sig.params))
        .map(|(p, &t)| format!("{}: {}", p.name, typed.table.display(t, names)))
        .collect();
    let generics: Vec<String> = (func.written_generics())
        .map(|g| generic_text(ast, g))
        .collect();
    let generics = match generics.is_empty() {
        true => String::new(),
        false => format!("<{}>", generics.join(", ")),
    };
    let ret = som_typeck::failures::returns_text(typed, names, f);
    let ret = match ret.as_str() {
        "()" => String::new(),
        _ => format!(" -> {ret}"),
    };
    let keyword = match (func.prop, func.writable) {
        (true, true) => "prop mut",
        (true, false) => "prop",
        _ => "fn",
    };
    let mut line = format!(
        "pub {keyword} {}{generics}({}){ret}",
        func.name,
        params.join(", ")
    );
    for w in &func.requires {
        line.push_str(&format!(" @require {}", where_text(ast, w)));
    }
    for w in &func.ensures {
        line.push_str(&format!(" @fact {}", where_text(ast, w)));
    }
    for e in &func.effects {
        line.push_str(&format!(" {}", effect_text(ast, e)));
    }
    line
}

/// `T`, `T: Hash + Eq`, `N: usize`, `F: fn(&T) -> bool`: a generic parameter as written.
fn generic_text(ast: &Ast, g: &Generic) -> String {
    let name = &g.name.name;
    if let Some(ty) = g.ty {
        return format!("{name}: {}", ast.type_text(ty));
    }
    if let Some(signature) = g.signature {
        return format!("{name}: {}", ast.type_text(signature));
    }
    let bounds: Vec<String> = g.bounds.iter().map(|b| bound_text(ast, b)).collect();
    match bounds.is_empty() {
        true => name.to_string(),
        false => format!("{name}: {}", bounds.join(" + ")),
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

/// What a condition says, as written, on one line: `.len < .capacity, "room to push"`.
fn where_text(ast: &Ast, w: &Where) -> String {
    let condition = ast.exprs.span(w.condition).get_text();
    let condition = condition.split_whitespace().collect::<Vec<_>>().join(" ");
    match &w.reason {
        Some(reason) => format!("{condition}, \"{reason}\""),
        None => condition,
    }
}

/// `@effect .len += 1`, or `@unchanged .len` for a property left as it was.
fn effect_text(ast: &Ast, e: &Effect) -> String {
    let prop = &e.prop.name;
    let expr = |id| {
        let text = ast.exprs.span(id).get_text();
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    match e.change {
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

/// `<T: Eq, N: usize>`, or nothing without generics.
fn generics_text(ast: &Ast, generics: &[Generic]) -> String {
    match generics.is_empty() {
        true => String::new(),
        false => {
            let generics: Vec<String> = generics.iter().map(|g| generic_text(ast, g)).collect();
            format!("<{}>", generics.join(", "))
        }
    }
}

/// `pub struct Point { pub x: f32, pub y: f32, .. }`, `..` for fields kept private, and
/// `pub enum Shape { Circle(f32), Rect { w: f32, h: f32 }, Empty }`.
fn struct_line(ast: &Ast, s: Id<Struct>) -> String {
    let strukt = &ast.structs[s];
    let generics = generics_text(ast, &strukt.generics);
    if let Some(variants) = &strukt.variants {
        let variants: Vec<String> = variants
            .iter()
            .map(|v| match v.kind {
                VariantKind::Unit => match v.value {
                    Some(value) => format!("{} = {value}", v.name),
                    None => v.name.to_string(),
                },
                VariantKind::Tuple => {
                    // `Jump(address: u16)`: with its fields' names, if they have them.
                    let types: Vec<String> = (v.fields.iter())
                        .map(|f| match v.named_by_position() {
                            true => format!("{}: {}", f.name, ast.type_text(f.ty)),
                            false => ast.type_text(f.ty),
                        })
                        .collect();
                    format!("{}({})", v.name, types.join(", "))
                }
                VariantKind::Named => format!("{} {{ {} }}", v.name, named_fields(ast, &v.fields)),
            })
            .collect();
        return match variants.is_empty() {
            true => format!("pub enum {}{generics}", strukt.name),
            false => format!(
                "pub enum {}{generics} {{ {} }}",
                strukt.name,
                variants.join(", ")
            ),
        };
    }
    let shown: Vec<&Field> = (strukt.fields.iter())
        .filter(|f| f.visibility == Visibility::Public)
        .collect();
    if shown.is_empty() && strukt.fields.is_empty() || strukt.handle {
        return format!("pub struct {}{generics}", strukt.name);
    }
    let mut fields: Vec<String> = shown
        .iter()
        .map(|f| format!("pub {}: {}", f.name, ast.type_text(f.ty)))
        .collect();
    if shown.len() < strukt.fields.len() {
        fields.push("..".into());
    }
    format!(
        "pub struct {}{generics} {{ {} }}",
        strukt.name,
        fields.join(", ")
    )
}

/// `w: f32, h: f32`: the fields of an enum's variant, which are as visible as the enum.
fn named_fields(ast: &Ast, fields: &[Field]) -> String {
    let fields: Vec<String> = (fields.iter())
        .map(|f| format!("{}: {}", f.name, ast.type_text(f.ty)))
        .collect();
    fields.join(", ")
}

/// A trait and its methods, the way an `impl` block is written:
/// `pub trait Iterator: Super {` with `type Item` and the methods indented under it.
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
    members
        .extend((tr.methods.iter()).map(|&m| format!("    {}", func_line(ast, names, typed, m))));
    let head = format!(
        "pub trait {}{}{supers}",
        tr.name,
        generics_text(ast, &tr.generics)
    );
    match members.is_empty() {
        true => head,
        false => format!("{head} {{\n{}\n}}", members.join("\n")),
    }
}

/// `pub const MAX_LEN: usize`: its type, not its value, which is the code's to change.
fn const_line(ast: &Ast, names: &Names, typed: &Typed, c: Id<Const>) -> String {
    let c = &ast.consts[c];
    let ty = match c.ty {
        Some(ty) => ast.type_text(ty),
        None => typed.table.display(typed.expr(c.value), names),
    };
    format!("pub const {}: {ty}", c.name)
}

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
            if !path.starts_with(&root)
                || source
                    .content()
                    .starts_with(crate::headers::IMPORTED_BANNER)
            {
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
