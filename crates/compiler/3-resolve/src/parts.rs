//! `test::return`, `test::a` and `Window::title` where a type is written: the type a function
//! gives, one of its parameters', or a field's. Each is an alias, without parameters, of the
//! type written there, so the type checker reads it as any alias, and finds cycles the same way.

use som_ast::{Ident, Path, TypeExpr};
use som_base::Id;

use crate::names::{DefId, DefKind};
use crate::{Expect, ResolveError, Resolver, visibility};

impl Resolver<'_> {
    /// What `path` names as a part of a function or struct: `Some(None)` if it's one but
    /// can't be named, reported; `None` if it isn't one, for the path to be read as usual.
    pub(crate) fn part_of(&mut self, path: &Path) -> Option<Option<DefId>> {
        let (last, prefix) = path.segments.split_last()?;
        // A type already, `som::io::File`: not a part.
        if prefix.is_empty() || self.lookup_qualified(path, Expect::Type).is_some() {
            return None;
        }
        let owner = self.part_owner(prefix)?;
        let owner_name = (prefix.iter().map(|s| &*s.name))
            .collect::<Vec<_>>()
            .join("::");
        let span = path.span();
        let target = match self.names.def(owner).kind {
            DefKind::Func(f) => {
                let func = &self.ast.funcs[f];
                if self.names.overloads(owner).len() > 1 {
                    self.errors.push(ResolveError::PartOfOverloaded {
                        owner: owner_name,
                        span,
                    });
                    return Some(None);
                }
                if &*last.name == som_lang::RETURN_PART {
                    match func.returns {
                        Some(ty) => ty,
                        None => {
                            self.errors.push(ResolveError::NoReturnType {
                                owner: owner_name,
                                span,
                            });
                            return Some(None);
                        }
                    }
                } else {
                    let param = (func.params.iter()).find(|p| p.name.name == last.name);
                    match param.and_then(|p| p.ty) {
                        Some(ty) => ty,
                        None => {
                            let available = (func.params.iter())
                                .filter(|p| p.ty.is_some())
                                .map(|p| p.name.name.to_string())
                                .chain(func.returns.map(|_| som_lang::RETURN_PART.to_string()))
                                .collect();
                            self.unknown_part(owner_name, last, "parameter", available);
                            return Some(None);
                        }
                    }
                }
            }
            DefKind::Struct(s) => {
                let strukt = &self.ast.structs[s];
                // Not a field: a method or a constant of the struct, read as usual.
                let index = (strukt.fields.iter()).position(|f| f.name.name == last.name)?;
                if let Some(hidden) =
                    visibility::hidden_field(self.ast, &self.names, s, index, self.viewer(&span))
                {
                    self.errors.push(ResolveError::NotVisible {
                        name: path.to_string(),
                        span,
                        hidden,
                    });
                    return Some(None);
                }
                strukt.fields[index].ty
            }
            _ => return None,
        };
        if self.owner_is_generic(owner) {
            self.errors.push(ResolveError::PartOfGeneric {
                owner: owner_name,
                span,
            });
            return Some(None);
        }
        Some(Some(self.part_alias(owner, &path.to_string(), target)))
    }

    /// The function or struct the path up to its last part names, if it names one, noted as
    /// used and checked to be visible here.
    fn part_owner(&mut self, prefix: &[Ident]) -> Option<DefId> {
        let found = match prefix {
            [only] => (self.lookup(&only.name, Expect::Func))
                .or_else(|| self.lookup(&only.name, Expect::Type)),
            _ => {
                let path = Path {
                    segments: prefix.to_vec(),
                    written: None,
                };
                (self.lookup_qualified(&path, Expect::Func))
                    .or_else(|| self.lookup_qualified(&path, Expect::Type))
            }
        };
        let owner = found.filter(|&def| match self.names.def(def).kind {
            DefKind::Func(_) => true,
            DefKind::Struct(s) => !self.ast.structs[s].is_enum(),
            _ => false,
        })?;
        self.note_import(self.names.def(owner).module);
        let span = (prefix.first().expect("a prefix").span.clone())
            .merge(&prefix.last().expect("a prefix").span);
        if let Some(hidden) = visibility::hidden(self.ast, &self.names, owner, self.viewer(&span)) {
            self.errors.push(ResolveError::NotVisible {
                name: (prefix.iter().map(|s| &*s.name))
                    .collect::<Vec<_>>()
                    .join("::"),
                span,
                hidden,
            });
        }
        Some(owner)
    }

    /// Whether what a part of `owner` is written with can name type parameters: its own, or
    /// for a method, its impl block's too.
    fn owner_is_generic(&self, owner: DefId) -> bool {
        match self.names.def(owner).kind {
            DefKind::Func(f) => !self.ast.funcs[f].generics.is_empty(),
            DefKind::Struct(s) => !self.ast.structs[s].generics.is_empty(),
            _ => false,
        }
    }

    /// The alias of the type `target` written in `owner`, one for every place it's named.
    fn part_alias(&mut self, owner: DefId, name: &str, target: Id<TypeExpr>) -> DefId {
        if let Some(&def) = self.parts.get(&target) {
            return def;
        }
        let module = self.names.def(owner).module;
        let span = self.ast.types.span(target).clone();
        let def = (self.names).define(name, DefKind::Alias { ty: target }, span, module);
        self.parts.insert(target, def);
        self.names.set_part_owner(def, owner);
        def
    }

    fn unknown_part(&mut self, owner: String, part: &Ident, kind: &'static str, available: Vec<String>) {
        self.errors.push(ResolveError::UnknownPart {
            owner,
            part: part.name.to_string(),
            kind,
            available,
            span: part.span.clone(),
        });
    }

    /// Who's looking, from `span` in the code being resolved.
    fn viewer<'s>(&self, span: &'s som_base::Span) -> visibility::Viewer<'s> {
        visibility::Viewer {
            module: Some(self.cx.module),
            file: span.source.identifier(),
            owner: self.cx.owner,
        }
    }
}

/// A type as written, with what each part in it stands for in its place: `string`, not
/// `test::return`. A cycle of parts stops where it starts again.
pub fn written_type(ast: &som_ast::Ast, names: &crate::Names, ty: Id<TypeExpr>) -> String {
    let followed = std::cell::Cell::new(0);
    ast.type_text_with(ty, &|id| {
        let def = names.ty(id)?;
        names.part_owner(def)?;
        let DefKind::Alias { ty: target } = names.def(def).kind else {
            return None;
        };
        followed.set(followed.get() + 1);
        (followed.get() <= 16).then_some(target)
    })
}

