//! `som::shader::each_uniform`, written for each type of uniforms: a struct's fields (going into
//! the program's own structs among them, `camera.pos`) or a shader closure's captures, each
//! one's index, name and value as a `som::shader::Uniform` passed to the host's `set`. The
//! names are the GPU's: the shader's uniforms, as `som_shader` declares them.

use std::collections::HashSet;

use som_lang::{LangStruct, LangTrait};
use som_mir::*;
use som_resolve::DefKind;

use super::Lowerer;

/// A uniform: its name, where it is from the `&U` (after its `Deref`), and its type; or, with
/// `pad`, none, where a struct in an array of them begins or ends.
struct Leaf {
    name: String,
    path: Vec<Step>,
    ty: TypeId,
    pad: bool,
}

/// A step from the `&U` to a uniform: a field, through a reference, or an array's item.
#[derive(Clone, Copy)]
enum Step {
    Field(usize),
    Deref,
    Item(usize),
}

impl Lowerer<'_> {
    /// The body of `each_uniform<U, F>(uniforms: &U, set: F)`, for `U` `uniforms` and `F`
    /// `set`: a call of `set` for each uniform the host can be given.
    pub(super) fn each_uniform_body(
        &mut self,
        uniforms: TypeId,
        set: TypeId,
        span: som_base::Span,
    ) -> Body {
        self.make_structs_through(uniforms, &mut HashSet::new());
        let mut leaves = Vec::new();
        self.uniform_leaves(uniforms, "", Vec::new(), &mut leaves, 0, false);

        let usize = self.mir.types.usize;
        let cstr = self.mir.types.cstr;
        let unit = self.mir.types.unit;
        let lent_u = self.mir.types.intern(Ty::Ref {
            mutable: false,
            to: uniforms,
        });
        let uniform = (self.names.lang_struct(LangStruct::Uniform))
            .map(|def| self.mir.types.intern(Ty::Struct(def, Vec::new())));
        let from = self.from_method();

        let mut locals = Arena::new();
        let mut local = |ty, name: Option<&str>| {
            locals.alloc(LocalDecl {
                ty,
                name: name.map(str::to_string),
                mutable: false,
                span: span.clone(),
                fixed: false,
            })
        };
        local(unit, None);
        let param_u = local(lent_u, Some("uniforms"));
        let param_set = local(set, Some("set"));
        let stmt = |kind| Statement {
            kind,
            span: span.clone(),
            reads: Vec::new(),
        };
        let mut stmts = Vec::new();

        if let (Some(uniform), Some((from_trait, from))) = (uniform, from) {
            self.make_structs_in(uniform);
            let body = self.closure_instance(set);
            let item = self.fn_item_instance(set);
            let pad_variant = match self.mir.types.get(uniform) {
                Ty::Struct(def, args) => (self.mir.struct_def(*def, args).variants.as_ref())
                    .and_then(|vs| vs.iter().position(|v| v.name == "Pad")),
                _ => None,
            };
            for (i, leaf) in leaves.into_iter().enumerate() {
                let value = local(uniform, None);
                let lent_ty = self.mir.types.intern(Ty::Ref {
                    mutable: false,
                    to: leaf.ty,
                });
                // A field the host can't be given is the shader's to report.
                let fits = som_typeck::traits::find_impl(
                    &self.typed.impls,
                    &self.mir.types,
                    from_trait,
                    uniform,
                    &[lent_ty],
                    &|t| t,
                )
                .is_some();
                if leaf.pad {
                    // `Uniform::Pad`: where a struct in an array begins or ends.
                    let Some(variant) = pad_variant else { continue };
                    stmts.push(stmt(StatementKind::StorageLive(value)));
                    stmts.push(stmt(StatementKind::Assign(
                        Place::local(value),
                        Rvalue::Struct {
                            ty: uniform,
                            variant: Some(variant),
                            fields: Vec::new(),
                        },
                    )));
                } else {
                    // Left out here, and said by the shader that declares it.
                    if !fits {
                        let unset = self.mir.unset_uniforms.entry(uniforms).or_default();
                        unset.push((leaf.name.clone(), leaf.ty));
                        continue;
                    }
                    let convert = self.instance(from, vec![uniform, lent_ty]);
                    let lent = local(lent_ty, None);
                    let mut place = Place::local(param_u).project(Projection::Deref);
                    for step in leaf.path {
                        place = place.project(match step {
                            Step::Field(i) => Projection::Field(i),
                            Step::Deref => Projection::Deref,
                            // An array's item: at an index held in a local of its own.
                            Step::Item(k) => {
                                let index = local(usize, None);
                                stmts.push(stmt(StatementKind::StorageLive(index)));
                                stmts.push(stmt(StatementKind::Assign(
                                    Place::local(index),
                                    Rvalue::Use(Operand::Const(Const {
                                        kind: ConstKind::Int(k as i128),
                                        ty: usize,
                                    })),
                                )));
                                Projection::Index(index)
                            }
                        });
                    }
                    stmts.push(stmt(StatementKind::StorageLive(lent)));
                    stmts.push(stmt(StatementKind::Assign(
                        Place::local(lent),
                        Rvalue::Ref {
                            mutable: false,
                            place,
                        },
                    )));
                    stmts.push(stmt(StatementKind::StorageLive(value)));
                    stmts.push(stmt(StatementKind::Assign(
                        Place::local(value),
                        Rvalue::Call {
                            func: convert,
                            args: vec![Operand::Move(Place::local(lent))],
                        },
                    )));
                }
                let done = local(unit, None);
                let mut args = vec![
                    Operand::Const(Const {
                        kind: ConstKind::Int(i as i128),
                        ty: usize,
                    }),
                    Operand::Const(Const {
                        kind: ConstKind::Str(leaf.name),
                        ty: cstr,
                    }),
                    Operand::Move(Place::local(value)),
                ];
                let call = match (body, item) {
                    // A closure's body, given the closure lent.
                    (Some(func), _) => {
                        let lent_set_ty = self.mir.types.intern(Ty::Ref {
                            mutable: false,
                            to: set,
                        });
                        let lent_set = local(lent_set_ty, None);
                        stmts.push(stmt(StatementKind::StorageLive(lent_set)));
                        stmts.push(stmt(StatementKind::Assign(
                            Place::local(lent_set),
                            Rvalue::Ref {
                                mutable: false,
                                place: Place::local(param_set),
                            },
                        )));
                        args.insert(0, Operand::Move(Place::local(lent_set)));
                        Rvalue::Call { func, args }
                    }
                    (None, Some(func)) => Rvalue::Call { func, args },
                    (None, None) => Rvalue::CallIndirect {
                        callee: Operand::Copy(Place::local(param_set)),
                        args,
                    },
                };
                stmts.push(stmt(StatementKind::StorageLive(done)));
                stmts.push(stmt(StatementKind::Assign(Place::local(done), call)));
            }
        }
        let mut blocks = Arena::new();
        blocks.alloc(Block {
            stmts,
            terminator: Terminator {
                kind: TerminatorKind::Return,
                span: span.clone(),
            },
        });
        Body {
            locals,
            arg_count: 2,
            outs: Vec::new(),
            two_phase: Vec::new(),
            moved_into: Vec::new(),
            blocks,
        }
    }

    /// `From`, and its `from`.
    fn from_method(&self) -> Option<(som_resolve::DefId, som_ast::Id<som_ast::Func>)> {
        let from = self.names.lang(LangTrait::From)?;
        let method = (self.trait_methods.iter())
            .find(|(f, (t, _))| *t == from && &*self.ast.funcs[**f].name.name == "from")
            .map(|(f, _)| *f)?;
        Some((from, method))
    }

    /// `ty`'s uniforms, from `path`, named after `prefix`: at the top, a struct's fields or a
    /// closure's captures; below it, the fields of the program's own structs; anything else
    /// is one.
    fn uniform_leaves(
        &mut self,
        ty: TypeId,
        prefix: &str,
        path: Vec<Step>,
        out: &mut Vec<Leaf>,
        depth: usize,
        in_array: bool,
    ) {
        // A `shader::Shaders`: the vertex shader's captures, then the fragment shader's, each
        // closure gone into as one at the top is.
        if depth == 0
            && let Ty::Struct(def, args) = self.mir.types.get(ty).clone()
            && self.names.lang_struct(LangStruct::Shaders) == Some(def)
        {
            for (i, (name, field)) in
                (self.mir.struct_def(def, &args).fields.clone().into_iter()).enumerate()
            {
                let mut at = path.clone();
                at.push(Step::Field(i));
                self.uniform_leaves(field, &format!("{prefix}{name}."), at, out, 0, false);
            }
            return;
        }
        // An array of plain structs, `[Sphere; 4]`: each one's fields, in order, each struct
        // beginning and ending 16 bytes on, as the GPU lays out an array of them.
        if let Ty::Array { element, len } = self.mir.types.get(ty).clone()
            && let Ty::Struct(def, args) = self.mir.types.get(element).clone()
            && let DefKind::Struct(_) = self.names.def(def).kind
            && self.mir.struct_def(def, &args).variants.is_none()
            && !self.mir.lang_structs.contains_key(&def)
            && depth < 16
        {
            let name = prefix.trim_end_matches('.');
            for k in 0..self.mir.types.len(len) as usize {
                let mut at = path.clone();
                at.push(Step::Item(k));
                self.uniform_leaves(element, &format!("{name}[{k}]."), at, out, depth + 1, true);
            }
            return;
        }
        let into = match self.mir.types.get(ty).clone() {
            Ty::Struct(def, args) => match self.names.def(def).kind {
                // A closure a shader's own captures hold: its captures are uniforms as the shader's are.
                DefKind::Closure(_) => depth < 16,
                // A generic struct nothing has used yet has no copy: it's a leaf, as a handle is.
                DefKind::Struct(_) if !self.mir.has_struct(def, &args) => false,
                DefKind::Struct(id) => {
                    let s = self.mir.struct_def(def, &args);
                    let plain = s.variants.is_none() && !s.handle;
                    let module = &self.ast.modules[self.names.def(def).module];
                    // The standard library's plain data, `shader::Area`, too: all its fields `pub`.
                    let open = !som_lang::is_std_module(&module.name)
                        || (self.ast.structs[id].fields.iter())
                            .all(|f| f.visibility == som_ast::Visibility::Public);
                    let own = !self.mir.lang_structs.contains_key(&def)
                        && open
                        && !module.path.to_string_lossy().starts_with('<');
                    plain && (depth == 0 || own) && depth < 16
                }
                _ => false,
            },
            _ => false,
        };
        // Within an array, a struct is gone into whatever it is: it's laid out as a struct.
        let into = into
            || (in_array
                && matches!(self.mir.types.get(ty), Ty::Struct(def, _) if matches!(self.names.def(*def).kind, DefKind::Struct(_)) && !self.mir.lang_structs.contains_key(def)));
        // A function a closure captures holds nothing to give.
        if !into && matches!(self.mir.types.get(ty), Ty::FnItem(..)) {
            return;
        }
        if !into {
            out.push(Leaf {
                name: prefix.trim_end_matches('.').to_string(),
                path,
                ty,
                pad: false,
            });
            return;
        }
        let pad = |out: &mut Vec<Leaf>| {
            out.push(Leaf {
                name: String::new(),
                path: Vec::new(),
                ty,
                pad: true,
            })
        };
        if in_array {
            pad(out);
        }
        let Ty::Struct(def, args) = self.mir.types.get(ty).clone() else {
            unreachable!("gone into structs only")
        };
        let fields = self.mir.struct_def(def, &args).fields.clone();
        let closure = matches!(self.names.def(def).kind, DefKind::Closure(_));
        for (i, (name, field)) in fields.into_iter().enumerate() {
            if matches!(self.mir.types.get(field), Ty::Unit) {
                continue;
            }
            let mut at = path.clone();
            at.push(Step::Field(i));
            // A capture that doesn't copy is lent: what it refers to.
            let field = match *self.mir.types.get(field) {
                Ty::Ref { to, .. } if depth == 0 || closure => {
                    at.push(Step::Deref);
                    to
                }
                _ => field,
            };
            self.uniform_leaves(
                field,
                &format!("{prefix}{name}."),
                at,
                out,
                depth + 1,
                in_array,
            );
        }
        if in_array {
            pad(out);
        }
    }
}
