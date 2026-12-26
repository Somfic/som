//! An impl's parameters written where nothing needs them: `impl<T> List<T>` and `impl List<T> where T` are
//! `impl List`, which is of every list, and `impl<T is Hash> Show for List<T>` is `impl Show for List where T is
//! Hash`. The formatter, which sees one file, writes them so too, if the struct is in that file.

use som_ast::{Ast, Impl, Item, ModuleId, Span, TypeExpr};

use crate::impls::declared;

/// An impl block's header that says its parameters in a longer way than it has to.
#[derive(Debug, Clone)]
pub struct ImplParams {
    /// What's needless as it stands, the `<T>`s: none if a bound moves to a `where`.
    pub needless: Vec<Span>,
    /// From after `impl` to what its `where` says.
    pub header: Span,
    /// What to write there.
    pub shorter: String,
}

/// The impl blocks of the unit being compiled, settled, whose parameters are written needlessly.
pub fn needless_impl_params(ast: &Ast) -> Vec<ImplParams> {
    let mut found: Vec<ImplParams> = Vec::new();
    for (m, module) in ast.modules.iter_with_ids().filter(|(m, _)| m.unit() == ast.unit) {
        for item in &module.items {
            if let Item::Impl(block) = item {
                found.extend(shorter(ast, m, block));
            }
        }
    }
    found.sort_by(|a, b| {
        (a.header.source.identifier(), a.header.start_offset).cmp(&(b.header.source.identifier(), b.header.start_offset))
    });
    // Once each: an `@for`'s body is written out once for each value.
    found.dedup_by(|a, b| {
        a.header.source.identifier() == b.header.source.identifier() && a.header.start_offset == b.header.start_offset
    });
    found
}

fn shorter(ast: &Ast, module: ModuleId, block: &Impl) -> Option<ImplParams> {
    let written = block.written.as_ref()?;
    let source = &written.header.source;
    let header = written.header.get_text();
    // What an `@for` writes out isn't what the file says, and a comment has to stay.
    if block.attribute.is_some() || header.contains("//") {
        return None;
    }
    let own: Option<Vec<Box<str>>> = match block.target_ty {
        Some(_) => None,
        None => declared(ast, module, &block.target)
            .map(|(_, params)| params.iter().map(|p| p.name.name.clone()).collect()),
    };
    // `List<T>`, its arguments parameters of the impl: every one, if they're the struct's own as it has them.
    let names: Option<Vec<Box<str>>> = (block.target_args.iter())
        .map(|&arg| match &ast.types[arg] {
            TypeExpr::Named { path, args } if args.is_empty() && path.segments.len() == 1 => {
                let name = &path.segments[0].name;
                block.generics.iter().any(|g| g.name.name == *name).then(|| name.clone())
            }
            _ => None,
        })
        .collect();
    let args = match (&written.args, names) {
        (Some(args), Some(names)) => match &own {
            Some(own) => (names == *own).then_some(args),
            // It may be every one: only what declares it says.
            None => return None,
        },
        _ => None,
    };
    let every = block.target_ty.is_none() && (written.args.is_none() || args.is_some());
    let own = own.filter(|_| every).unwrap_or_default();
    let said = |i: usize| -> bool {
        let entry = &written.said[i];
        let elsewhere = (written.said.iter().enumerate()).any(|(j, o)| {
            o.name == entry.name && (!o.plain || j < i)
        });
        // A value's type, `N: usize`, is the struct's to say.
        !(entry.plain && elsewhere || (entry.plain || entry.typed) && own.contains(&entry.name))
    };
    let kept: Vec<usize> = (0..written.said.len()).filter(|&i| said(i)).collect();
    if written.params.is_none() && args.is_none() && kept.len() == written.said.len() {
        return None;
    }
    let text = |start: usize, end: usize| {
        Span::from_range(start..end, source.clone()).get_text().trim().to_string()
    };
    let start = (written.params.as_ref()).map_or(written.header.start_offset, |p| p.start_offset + p.length);
    let end = args.map_or(written.target_end, |a| a.start_offset);
    let mut shorter = format!(" {}", text(start, end));
    for (n, &i) in kept.iter().enumerate() {
        shorter.push_str(if n == 0 { " where " } else { ", " });
        shorter.push_str(&written.said[i].span.get_text());
    }
    // `<T is Hash>` isn't needless: it's somewhere else.
    let moved = kept.iter().any(|&i| {
        (written.params.as_ref()).is_some_and(|p| written.said[i].span.start_offset < p.start_offset + p.length)
    });
    let needless = match moved {
        true => Vec::new(),
        false => {
            let dropped = (0..written.said.len()).filter(|i| !kept.contains(i)).map(|i| &written.said[i].span);
            match (&written.params, args) {
                (None, None) => dropped.cloned().collect(),
                (params, args) => params.iter().chain(args).cloned().collect(),
            }
        }
    };
    Some(ImplParams { needless, header: written.header.clone(), shorter })
}
