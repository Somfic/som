//! What's around a shader: its inputs, uniforms and output, and the entry point that calls
//! it.

use som_base::message::{code, field};
use som_base::{Message, Notes, msg, reason};
use som_lang::LangStruct;
use som_mir::*;

use crate::error::{NoGpu, Problem};
use crate::names::ident;
use crate::types::Scalar;
use crate::{Translator, UniformKind, UniformNode};

/// A vertex shader drawing one triangle over the whole of what's drawn to (the
/// viewport, which the host sets to where the shader goes): `uv` from (0, 0) at its top left
/// to (1, 1) at its bottom right.
/// Which pixel a fragment shader is drawing, in pixels from the top left of what's drawn to: set
/// where `fs_main` starts, for `shader::pixel()` anywhere below it.
pub(crate) const PIXEL: &str = "som_pixel";

const VERTEX: &str = "struct SomVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> SomVertex {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: SomVertex;
    out.position = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    out.color = vec4<f32>(1.0);
    return out;
}
";

/// What a fragment shader giving a struct writes: a target for each field, `t0`, `t1`…
pub(crate) const TARGETS: &str = "SomTargets";

/// At most this many fields in what a fragment shader gives: WebGPU's least limit on how many
/// textures a pass draws to.
const MOST_TARGETS: usize = 8;

/// The declaration of the host's list of textures, `@group(1) @binding(0)`, and of the samplers they're
/// read with where `globals`, with nothing bound beside the uniforms, haven't declared them. A group of
/// its own, as WebGPU has no array of textures in the one a uniform buffer is in.
pub(crate) fn texture_list(globals: &str) -> String {
    use crate::body::{SAMPLER, SAMPLER_SMOOTH, TEXTURES};
    let mut out = String::new();
    for (binding, sampler) in [(1, SAMPLER), (2, SAMPLER_SMOOTH)] {
        let declared = format!("@group(0) @binding({binding}) var {sampler}: sampler;\n");
        if !globals.contains(&declared) {
            out.push_str(&declared);
        }
    }
    out.push_str(&format!("@group(1) @binding(0) var {TEXTURES}: binding_array<texture_2d<f32>>;\n"));
    out
}

/// The uniforms, as they're declared.
#[derive(Default)]
struct Wgsl {
    /// `SomUniforms`' members.
    members: Vec<String>,
    member_names: std::collections::HashSet<String>,
    /// Each texture and storage buffer, declared, in order.
    bound: Vec<String>,
}

impl Wgsl {
    /// A member for the uniform at `path`, `camera.pos`: `camera_pos`.
    fn member(&mut self, path: &str) -> String {
        let base = crate::names::member(&ident(path));
        let mut name = base.clone();
        let mut n = 2;
        while !self.member_names.insert(name.clone()) {
            name = format!("{base}_{n}");
            n += 1;
        }
        name
    }
}

#[derive(Default)]
pub(crate) struct Main {
    /// Inputs, uniforms and output, before everything else.
    pub globals: String,
    pub main: String,
    /// For a kernel, the entry point it has if it waits at a barrier: every thread of each
    /// group runs it, so all reach the barrier, and only those of an item store one.
    pub waiting: Option<String>,
}

/// What a shader's parameter is given.
enum Param {
    /// A `Fragment` or `&Fragment`.
    Fragment(TypeId),
    /// A `&` to a struct of uniforms.
    Uniforms,
    /// What its vertex shader passes on: a struct of the program's own.
    Varyings(TypeId),
    Unit,
}

impl Translator<'_> {
    pub(crate) fn fragment(&mut self) -> Main {
        match self.try_fragment() {
            Ok(main) => main,
            Err(problem) => {
                self.fail(self.entry, problem);
                Main::default()
            }
        }
    }

    fn try_fragment(&mut self) -> Result<Main, Problem> {
        let func = &self.mir.funcs[self.entry];
        let span = crate::head(&func.span);
        let body = func.body.as_ref().expect("a shader has a body");
        let problem = |message: Message, label: Message, notes: Notes| Problem {
            message,
            span: span.clone(),
            label,
            notes,
        };
        let shape = || {
            reason(msg![
                "a fragment shader takes a ",
                code("Fragment"),
                " or what its vertex shader returns, may take a ",
                code("&"),
                " to a struct of uniforms, and returns the pixel's colour: a ",
                code("Color"),
                ", fully opaque, or a ",
                code("Color<Translucent>"),
                " or ",
                code("Vector<4, f32>"),
                ", blended by its alpha, or a struct of numbers and vectors, one target to draw to for each field"
            ])
        };

        // Three numbers, an opaque colour: given its alpha, 1, where it's written out.
        let colour = match self.vector(func.ret) {
            Some((Scalar::Float, 4)) => Some(false),
            Some((Scalar::Float, 3)) => Some(true),
            _ => None,
        };
        // Otherwise a struct of numbers and vectors, or one of them: each a target.
        let plain_struct = matches!(self.mir.types.get(func.ret), Ty::Struct(def, args)
            if self.mir.struct_def(*def, args).variants.is_none());
        let targets = colour.is_none()
            && (self.passed_whole(func.ret).is_some() || plain_struct);
        if colour.is_none() && !targets {
            return Err(problem(
                msg![
                    "a fragment shader returns the pixel's colour, not a ",
                    self.ty_part(func.ret)
                ],
                msg!["it returns a ", self.ty_part(func.ret)],
                shape(),
            ));
        }
        let opaque = colour == Some(true);
        let mut params = Vec::new();
        let mut uniforms = None;
        let mut input = false;
        for (i, &param) in func.params.iter().enumerate() {
            let param_span = body.locals[Local::new(i + 1)].span.clone();
            let (by_ref, to) = match self.mir.types.get(param) {
                Ty::Ref { mutable: false, to } => (true, *to),
                _ => (false, param),
            };
            params.push(if self.is_unit(param) {
                Param::Unit
            } else if self.is_lang(to, LangStruct::Fragment) && !std::mem::replace(&mut input, true)
            {
                Param::Fragment(to)
            } else if !by_ref
                && (self.passed_whole(to).is_some()
                    || matches!(self.mir.types.get(to), Ty::Struct(def, args)
                        if self.mir.struct_def(*def, args).variants.is_none()))
                && !std::mem::replace(&mut input, true)
            {
                Param::Varyings(to)
            } else if by_ref
                && matches!(self.mir.types.get(to), Ty::Struct(def, args)
                    if self.mir.struct_def(*def, args).variants.is_none())
                && uniforms.replace(to).is_none()
            {
                Param::Uniforms
            } else {
                return Err(Problem {
                    span: param_span,
                    ..problem(
                        msg!["a fragment shader can't take a ", self.ty_part(param)],
                        msg!["this is a ", self.ty_part(param)],
                        shape(),
                    )
                });
            });
        }

        let (uniforms, own) = self.paired(uniforms);
        self.uniforms = uniforms;
        let mut globals = self.uniform_fields(uniforms, &span)?;
        // Drawn with a vertex shader of the program's, which passes on what it takes.
        let varyings = params.iter().find_map(|p| match p {
            Param::Varyings(ty) => Some(*ty),
            _ => None,
        });
        if let Some(out) = varyings {
            globals.push_str(&self.varyings_struct(out, &span)?);
        }

        let mut args = Vec::new();
        for (i, param) in params.into_iter().enumerate() {
            args.push(match param {
                Param::Unit => continue,
                Param::Fragment(ty) => {
                    let members = (self.members(ty)).map_err(|no| no.at(&span, "it".into()))?;
                    let Ty::Struct(def, struct_args) = self.mir.types.get(ty).clone() else {
                        unreachable!("`Fragment` is a struct")
                    };
                    let fields = self.mir.struct_def(def, &struct_args).fields.clone();
                    let mut parts = Vec::new();
                    for (_, _, index) in members {
                        parts.push(match fields[index].0.as_str() {
                            "uv" => "v.uv",
                            "color" => "v.color",
                            "position" => "v.position",
                            // `uv` goes from 0 to 1 across what's drawn, so a pixel's step is one
                            // over how many there are.
                            "size" => "round(1.0 / vec2<f32>(dpdx(v.uv.x), dpdy(v.uv.y)))",
                            other => unreachable!("`Fragment` has no `{other}`"),
                        });
                    }
                    let name = self.ty(ty).map_err(|no| no.at(&span, "it".into()))?;
                    format!("{name}({})", parts.join(", "))
                }
                // Read where they are, not passed.
                Param::Uniforms => {
                    self.entry_bound.push((i, own.clone()));
                    continue;
                }
                Param::Varyings(ty) => self.from_varyings(ty, &span)?,
            });
        }

        let shader = self.func_name(self.entry, &self.entry_bound.clone());
        let call = format!("{shader}({})", args.join(", "));
        let (returns, result) = if targets {
            let ret = func.ret;
            let leaves = self.leaf_fields(
                ret,
                |t| msg!["it returns a ", t.ty_part(ret)],
                &span,
                "a target to draw to",
            )?;
            if leaves.len() > MOST_TARGETS {
                return Err(problem(
                    msg![
                        code(self.display(ret)),
                        " has more than ",
                        MOST_TARGETS.to_string(),
                        " fields"
                    ],
                    msg!["it returns a ", self.ty_part(ret)],
                    reason("WebGPU draws to at most 8 targets at once"),
                ));
            }
            // No texture has three channels: a `vec3` is written as a `vec4`, its fourth 0.
            let widened = |native: &str, value: String| match native
                .strip_prefix("vec3<")
                .and_then(|rest| rest.strip_suffix('>'))
            {
                Some(scalar) => {
                    let zero = match scalar {
                        "f32" => "0.0",
                        "i32" => "0",
                        _ => "0u",
                    };
                    (format!("vec4<{scalar}>"), format!("vec4<{scalar}>({value}, {zero})"))
                }
                None => (native.to_string(), value),
            };
            let (whole, call_one) = (self.passed_whole(ret).is_some(), call.clone());
            let (mut lines, mut parts) = (Vec::new(), Vec::new());
            for (i, (native, _)) in leaves.iter().enumerate() {
                let value = if whole {
                    call_one.clone()
                } else {
                    let index = self.field_index(ret, i);
                    let member = (self.member_name(ret, index)).map_err(|no| no.at(&span, "it".into()))?;
                    format!("r.{member}")
                };
                let (native, value) = widened(native, value);
                lines.push(format!("    @location({i}) t{i}: {native},"));
                parts.push(value);
            }
            globals.push_str(&format!("struct {TARGETS} {{\n{}\n}}\n", lines.join("\n")));
            let result = if whole {
                format!("return {TARGETS}({});", parts.join(", "))
            } else {
                format!("let r = {call};\n    return {TARGETS}({});", parts.join(", "))
            };
            (TARGETS, result)
        } else {
            let colour = match opaque {
                true => format!("vec4<f32>({call}, 1.0)"),
                false => call,
            };
            ("@location(0) vec4<f32>", format!("return {colour};"))
        };
        // Which pixel is being drawn, where any function can read it (`shader::pixel()`).
        globals.push_str(&format!("var<private> {PIXEL}: vec2<f32>;\n"));
        let main = match varyings {
            Some(_) => format!(
                "@fragment\nfn fs_main(v: {}) -> {returns} {{\n    {PIXEL} = v.position.xy;\n    {result}\n}}\n",
                crate::vertex::VARYINGS,
            ),
            // Over a rectangle: the vertex shader is its own.
            None => format!(
                "{VERTEX}\n@fragment\nfn fs_main(v: SomVertex) -> {returns} {{\n    {PIXEL} = v.position.xy;\n    {result}\n}}\n",
            ),
        };
        Ok(Main {
            globals,
            main,
            waiting: None,
        })
    }

    /// The globals declaring uniforms `ty`, checking each can be one; where each is read from
    /// goes in `uniform_nodes`.
    pub(crate) fn uniform_fields(
        &mut self,
        uniforms: Option<TypeId>,
        span: &som_base::Span,
    ) -> Result<String, Problem> {
        let problem = |message: Message, label: Message, notes: Notes| Problem {
            message,
            span: span.clone(),
            label,
            notes,
        };
        for (ty, prefix) in self.uniform_groups(uniforms) {
            let own = self.own_group(&prefix);
            let Ty::Struct(def, args) = self.mir.types.get(ty).clone() else {
                unreachable!("uniforms are a struct")
            };
            let fields = self.mir.struct_def(def, &args).fields.clone();
            // A closure's captures are its uniforms.
            let closure = self.mir.struct_def(def, &args).name == "closure";
            let struct_name = self.display(ty);
            self.uniform_paths.insert(ty, Some(prefix.clone()));
            for (name, member_ty) in &fields {
                self.note_uniform_paths(*member_ty, format!("{prefix}{name}."), 0);
            }
            for (name, member_ty) in &fields {
                let member_ty = *member_ty;
                if self.is_unit(member_ty) {
                    continue;
                }
                let what = || match closure {
                    true => msg!["it captures ", code(name)],
                    false => msg![
                        "its uniforms include ",
                        field(format!("{struct_name}.{name}"))
                    ],
                };
                // What the host has no way to set, as there's no `From<&T> for Uniform`: the
                // shader would read nothing there, a 0.
                let unset = (self.mir.unset_uniforms.get(&ty).into_iter().flatten())
                    .find(|(path, _)| path == name || path.starts_with(&format!("{name}.")))
                    .cloned();
                if let Some((path, unset_ty)) = unset {
                    return Err(problem(
                        msg!["the host can't give the GPU ", code(path), ", a ", self.ty_part(unset_ty)],
                        what(),
                        reason(msg![
                            "a uniform's type needs an ",
                            code(format!("impl From<&{}> for shader::Uniform", self.display(unset_ty))),
                            ", which says how it's set"
                        ]),
                    ));
                }
                // A buffer captured without copying: bound as it would be if it copied.
                if self.is_handle(member_ty) {
                    continue;
                }
                // Captured without copying: a reference, which the GPU can't be given.
                if let Ty::Ref { to, .. } = *self.mir.types.get(member_ty) {
                    let index = fields
                        .iter()
                        .position(|(n, _)| n == name)
                        .expect("its own field");
                    // What the shader being compiled reads of it, if it's its own.
                    let read = match own {
                        true => self.copies_read(index, name, to),
                        false => Vec::new(),
                    };
                    let hint = match &read[..] {
                        [] => reason(msg![
                            "a shader closure's captures are its uniforms"
                        ]).advice(msg![
                            "capture copies of what it uses, ",
                            code(format!("let x = {name}.x;")),
                            " before the closure"
                        ]),
                        paths => {
                            let lets: Vec<String> = (paths.iter())
                                .map(|p| {
                                    format!("let {} = {p};", p.rsplit('.').next().unwrap_or(p))
                                })
                                .collect();
                            reason(msg![
                                "a shader closure's captures are its uniforms, and it reads ",
                                code(paths.join(", "))
                            ]).advice(msg![
                                "capture copies of those, ",
                                code(lets.join(" ")),
                                " before the closure, and use them in it"
                            ])
                        }
                    };
                    return Err(problem(
                        msg![
                            "a shader can't capture ",
                            code(name),
                            ", a ",
                            self.ty_part(to),
                            ", which doesn't copy"
                        ],
                        what(),
                        hint,
                    ));
                }
                // All declared below, in one buffer.
                if !self.is_handle(member_ty) && !self.uniform_fits(member_ty, 0) {
                    return Err(self.unfit(span, what(), member_ty));
                }
            }
        }
        self.wgsl_uniforms(uniforms)
            .map_err(|no| no.at(span, "its uniforms".into()))
    }

    /// The structs the uniforms are made of, each with where it is in them: `uniforms` itself,
    /// at `""`, or for a `shader::Shaders`, each closure's captures, the vertex shader's first, at
    /// `"vertex."` and `"fragment."`.
    fn uniform_groups(&self, uniforms: Option<TypeId>) -> Vec<(TypeId, String)> {
        let Some(ty) = uniforms else {
            return Vec::new();
        };
        match self.shaders_of(ty) {
            Some((vertex, fragment)) => vec![
                (vertex, "vertex.".to_string()),
                (fragment, "fragment.".to_string()),
            ],
            None => vec![(ty, String::new())],
        }
    }

    /// A `shader::Shaders`' two closures.
    fn shaders_of(&self, ty: TypeId) -> Option<(TypeId, TypeId)> {
        match self.mir.types.get(ty) {
            Ty::Struct(def, args)
                if self.mir.lang_structs.get(def) == Some(&LangStruct::Shaders) =>
            {
                Some((args[0], args[1]))
            }
            _ => None,
        }
    }

    /// Whether the group of uniforms at `prefix` is the shader's own captures, not the other
    /// shader's of a `shader::Shaders`.
    fn own_group(&self, prefix: &str) -> bool {
        prefix.is_empty() || prefix == self.own_prefix()
    }

    /// Where the shader's own captures are among the uniforms of a `shader::Shaders`.
    fn own_prefix(&self) -> &'static str {
        match self.mir.stages.get(&self.entry) {
            Some(som_lang::Stage::Vertex) => "vertex.",
            _ => "fragment.",
        }
    }

    /// For a shader asked for as one of a `shader::Shaders`: its uniforms are the `Shaders`, and
    /// its own captures, `uniforms`, are read where they are in it. Otherwise `uniforms`.
    pub(crate) fn paired(&self, uniforms: Option<TypeId>) -> (Option<TypeId>, String) {
        match self.mir.paired.get(&self.entry) {
            Some(&shaders) => (
                Some(shaders),
                self.own_prefix().trim_end_matches('.').to_string(),
            ),
            None => (uniforms, String::new()),
        }
    }

    pub(crate) fn uniform_node(
        &mut self,
        path: &str,
        ty: TypeId,
        value: String,
        kind: UniformKind,
    ) {
        self.uniform_nodes
            .insert(path.to_string(), UniformNode { ty, value, kind });
    }

    /// What's bound apart from the uniform buffer: a texture or a storage buffer, or a
    /// reference to one, as a closure captures a buffer, which doesn't copy.
    pub(crate) fn is_handle(&self, ty: TypeId) -> bool {
        let ty = match *self.mir.types.get(ty) {
            Ty::Ref { to, .. } => to,
            _ => ty,
        };
        self.is_lang(ty, LangStruct::Texture)
            || self.is_lang(ty, LangStruct::Written)
            || self.is_lang(ty, LangStruct::DepthMap)
            || self.is_lang(ty, LangStruct::TextureArray)
            || self.is_lang(ty, LangStruct::Cube)
            || self.is_lang(ty, LangStruct::Volume)
            || self.is_lang(ty, LangStruct::WrittenVolume)
            || self.is_lang(ty, LangStruct::Buffer)
            || self.is_lang(ty, LangStruct::Synced)
            || self.is_lang(ty, LangStruct::Image)
            || self.is_lang(ty, LangStruct::Atomic)
            || self.is_lang(ty, LangStruct::Scattered)
            || self.is_lang(ty, LangStruct::Shared)
            || self.is_lang(ty, LangStruct::Accelerated)
            || self.holds_only_handles(ty, 0)
    }

    /// Whether `text` names a texture or buffer bound on its own.
    pub(crate) fn is_bound(&self, text: &str) -> bool {
        self.textures.values().any(|global| global == text)
    }

    /// Whether `ty`, or what it refers to, is a texture a shader can hold as a value, or a struct of only those: its number and
    /// size, which finds it in the host's list. Not one of whole numbers, which the list, of floats, can't have in it.
    pub(crate) fn is_listed(&self, ty: TypeId) -> bool {
        let ty = match *self.mir.types.get(ty) {
            Ty::Ref { to, .. } => to,
            _ => ty,
        };
        if self.is_lang(ty, LangStruct::Texture) {
            return self.texture_scalar(ty) == "f32";
        }
        let Ty::Struct(def, args) = self.mir.types.get(ty) else {
            return false;
        };
        self.holds_only_handles(ty, 0)
            && (self.mir.struct_def(*def, args).fields.iter())
                .all(|&(_, field)| self.is_unit(field) || self.is_listed(field))
    }

    /// Whether `ty`, a struct, is one of the uniforms' own that holds a texture: WGSL's struct for it leaves that out, as it's
    /// bound on its own, so it can't be one a buffer holds too.
    pub(crate) fn has_textures_bound(&self, ty: TypeId) -> bool {
        let Ty::Struct(def, args) = self.mir.types.get(ty) else {
            return false;
        };
        self.uniform_paths.contains_key(&ty)
            && (self.mir.struct_def(*def, args).fields.iter()).any(|&(_, field)| self.is_handle(field))
    }

    /// Whether `ty` is a struct of the program's own holding only buffers, images, `Atomic`s
    /// and textures, or structs of those: bound as they are, field by field, so it's lent to a
    /// closure or a function as one of them is.
    pub(crate) fn holds_only_handles(&self, ty: TypeId, depth: usize) -> bool {
        if depth > 8 || !self.own_struct(ty) {
            return false;
        }
        let Ty::Struct(def, args) = self.mir.types.get(ty) else {
            return false;
        };
        let fields = &self.mir.struct_def(*def, args).fields;
        let mut any = false;
        for &(_, field) in fields {
            if self.is_unit(field) {
                continue;
            }
            let held = matches!(self.mir.types.get(field), Ty::Struct(..))
                && (self.is_lang(field, LangStruct::Texture)
                    || self.is_lang(field, LangStruct::Written)
                    || self.is_lang(field, LangStruct::DepthMap)
                    || self.is_lang(field, LangStruct::TextureArray)
                    || self.is_lang(field, LangStruct::Cube)
                    || self.is_lang(field, LangStruct::Volume)
                    || self.is_lang(field, LangStruct::WrittenVolume)
                    || self.is_lang(field, LangStruct::Buffer)
                    || self.is_lang(field, LangStruct::Synced)
                    || self.is_lang(field, LangStruct::Image)
                    || self.is_lang(field, LangStruct::Atomic)
                    || self.is_lang(field, LangStruct::Scattered)
                    || self.is_lang(field, LangStruct::Accelerated)
                    || self.holds_only_handles(field, depth + 1));
            if !held {
                return false;
            }
            any = true;
        }
        any
    }

    /// The error for uniform `what`, of type `ty`, which the host can't set.
    fn unfit(&self, span: &som_base::Span, what: Message, ty: TypeId) -> Problem {
        Problem {
            message: msg!["a uniform can't be a ", self.ty_part(ty)],
            span: span.clone(),
            label: msg![what, ", a ", self.ty_part(ty)],
            notes: reason(msg![
                "a uniform is a ",
                code("f32"),
                ", ",
                code("i32"),
                ", ",
                code("u32"),
                ", ",
                code("bool"),
                ", a ",
                code("Vector"),
                " of 2 to 4 of those, an array of numbers or vectors, a ",
                code("Texture"),
                ", or a struct of the program's own holding those"
            ]),
        }
    }

    /// Uniforms `ty`'s declarations; where each part of them is read from goes in `uniform_nodes`.
    ///
    /// Every uniform but a texture is a member of one struct, `SomUniforms`, in one buffer
    /// (binding 0), in the order `som::shader::each_uniform` gives them to the host, which lays
    /// them out by WGSL's rules for a uniform buffer: each at the next multiple of its
    /// alignment, 4 for a number, 8 for a `vec2`, 16 for a `vec3` or `vec4`. An array's items
    /// are 16 bytes apart, so one of numbers or `vec2`s is of `vec4`s, using the first of
    /// each. A `bool` is a `u32`. The sampler is binding 1, and each texture the next, in
    /// order.
    fn wgsl_uniforms(&mut self, ty: Option<TypeId>) -> Result<String, NoGpu> {
        let mut w = Wgsl::default();
        for (ty, prefix) in self.uniform_groups(ty) {
            let mut made = Vec::new();
            let Ty::Struct(def, args) = self.mir.types.get(ty).clone() else {
                unreachable!("uniforms are a struct")
            };
            let mut by_index = std::collections::HashMap::new();
            for (i, (name, field)) in self
                .mir
                .struct_def(def, &args)
                .fields
                .clone()
                .into_iter()
                .enumerate()
            {
                if self.is_unit(field) {
                    continue;
                }
                if let Some(value) = self.wgsl_leaf(&mut w, field, &format!("{prefix}{name}"), 1)? {
                    by_index.insert(i, value);
                }
            }
            // In the order of the struct's members, which leave its textures out.
            for (_, _, i) in self.members(ty)? {
                made.push(by_index.remove(&i).expect("each member is made"));
            }
            let name = self.ty(ty)?;
            let value = match made.is_empty() {
                true => format!("{name}(false)"),
                false => format!("{name}({})", made.join(", ")),
            };
            self.uniform_node(prefix.trim_end_matches('.'), ty, value, UniformKind::Struct);
        }
        // A kernel over an image: its width, after every uniform, as the host gives it.
        if self.position_width {
            w.members
                .push(self.member_line(crate::compute::WIDTH, "u32"));
        }
        // A kernel that gives nothing: how many times it runs, as the host gives it.
        if self.runs_counted {
            w.members
                .push(self.member_line(crate::compute::COUNT, "u32"));
        }
        let mut globals = String::new();
        if !w.members.is_empty() {
            globals.push_str(&self.struct_text("SomUniforms", &w.members));
            globals.push_str("@group(0) @binding(0) var<uniform> som_u: SomUniforms;\n");
        }
        if !w.bound.is_empty() {
            globals.push_str(&format!(
                "@group(0) @binding(1) var {}: sampler;\n",
                crate::body::SAMPLER
            ));
            globals.push_str(&format!(
                "@group(0) @binding(2) var {}: sampler;\n",
                crate::body::SAMPLER_SMOOTH
            ));
        }
        // A depth map is compared with a sampler of its own, binding 3, which moves the textures
        // and buffers on by one: only where there's a depth map, as the host does.
        let compares = w.bound.iter().any(|b| b.ends_with("texture_depth_2d_array"));
        if compares {
            globals.push_str(&format!(
                "@group(0) @binding(3) var {}: sampler_comparison;\n",
                crate::body::SAMPLER_COMPARE
            ));
        }
        let first = if compares { 4 } else { 3 };
        for (i, declared) in w.bound.iter().enumerate() {
            globals.push_str(&format!("@group(0) @binding({}) {declared};\n", i + first));
        }
        self.bindings = w.bound.len() + usize::from(compares);
        Ok(globals)
    }

    /// Uniform `ty` at `path`, `depth` structs in: its members added to `w`, and the value
    /// made from them, or `None` for a texture.
    fn wgsl_leaf(
        &mut self,
        w: &mut Wgsl,
        ty: TypeId,
        path: &str,
        depth: usize,
    ) -> Result<Option<String>, NoGpu> {
        // A buffer a closure captures: the buffer, read through the reference.
        let ty = match *self.mir.types.get(ty) {
            Ty::Ref { to, .. } if self.is_handle(to) => to,
            _ => ty,
        };
        if self.is_lang(ty, LangStruct::Texture) {
            let name = self.unique(format!("tex_{}", ident(path)));
            self.textures.insert(path.to_string(), name.clone());
            w.bound.push(format!("var {name}: texture_2d<{}>", self.texture_scalar(ty)));
            self.uniform_node(path, ty, name, UniformKind::Member);
            return Ok(None);
        }
        // A texture a kernel writes: stored to in its format, which WGSL names. Not by a vertex
        // shader, which WebGPU doesn't let.
        if self.is_lang(ty, LangStruct::Written) {
            if self.mir.stages.get(&self.entry) == Some(&som_lang::Stage::Vertex) {
                return Err(NoGpu::new(
                    msg![code("shader::Written"), " textures in a vertex shader"],
                    reason(msg!["WebGPU only lets a kernel or a fragment shader write a texture"]),
                ));
            }
            let declared = self.ty(ty)?;
            let name = self.unique(format!("tex_{}", ident(path)));
            self.textures.insert(path.to_string(), name.clone());
            w.bound.push(format!("var {name}: {declared}"));
            self.uniform_node(path, ty, name, UniformKind::Member);
            return Ok(None);
        }
        // A volume, read or written: one texture of three dimensions. A written one not by a vertex shader, which WebGPU doesn't let.
        if self.is_lang(ty, LangStruct::Volume) || self.is_lang(ty, LangStruct::WrittenVolume) {
            if self.is_lang(ty, LangStruct::WrittenVolume) && self.mir.stages.get(&self.entry) == Some(&som_lang::Stage::Vertex) {
                return Err(NoGpu::new(
                    msg![code("shader::WrittenVolume"), "s in a vertex shader"],
                    reason(msg!["WebGPU only lets a kernel or a fragment shader write a texture"]),
                ));
            }
            let declared = self.ty(ty)?;
            let name = self.unique(format!("vol_{}", ident(path)));
            self.textures.insert(path.to_string(), name.clone());
            w.bound.push(format!("var {name}: {declared}"));
            self.uniform_node(path, ty, name, UniformKind::Member);
            return Ok(None);
        }
        // A texture of layers, or a cube: one texture of the kind WGSL has.
        if self.is_lang(ty, LangStruct::TextureArray) || self.is_lang(ty, LangStruct::Cube) {
            let (prefix, declared) = match self.is_lang(ty, LangStruct::Cube) {
                true => ("cube", "texture_cube<f32>"),
                false => ("layers", "texture_2d_array<f32>"),
            };
            let name = self.unique(format!("{prefix}_{}", ident(path)));
            self.textures.insert(path.to_string(), name.clone());
            w.bound.push(format!("var {name}: {declared}"));
            self.uniform_node(path, ty, name, UniformKind::Member);
            return Ok(None);
        }
        // A depth map: a depth texture of layers, compared with the sampler that does.
        if self.is_lang(ty, LangStruct::DepthMap) {
            let name = self.unique(format!("depth_{}", ident(path)));
            self.textures.insert(path.to_string(), name.clone());
            w.bound.push(format!("var {name}: texture_depth_2d_array"));
            self.uniform_node(path, ty, name, UniformKind::Member);
            return Ok(None);
        }
        // An image: a storage buffer, and its width, which the host gives after binding it.
        if self.is_lang(ty, LangStruct::Image) {
            let name = self.unique(format!("buf_{}", ident(path)));
            self.textures.insert(path.to_string(), name.clone());
            w.bound
                .push(format!("var<storage, read> {name}: array<u32>"));
            let width = format!("{}_width", ident(path));
            w.members.push(self.member_line(&width, "u32"));
            self.image_widths
                .insert(name.clone(), format!("som_u.{width}"));
            self.uniform_node(path, ty, name, UniformKind::Member);
            return Ok(None);
        }
        // Numbers many threads change at once: a storage buffer it writes, of atomics. A vertex
        // shader can't write one.
        if self.is_lang(ty, LangStruct::Atomic) {
            if self.mir.stages.get(&self.entry) == Some(&som_lang::Stage::Vertex) {
                return Err(NoGpu::new(
                    msg![code("shader::Atomic"), "s in a vertex shader"],
                    reason(msg![
                        "WebGPU only lets a kernel or a fragment shader change one"
                    ]),
                ));
            }
            let Ty::Struct(_, args) = self.mir.types.get(ty).clone() else {
                unreachable!("an Atomic is a struct")
            };
            let element = match args.first().map(|&a| self.mir.types.get(a).clone()) {
                Some(Ty::Int(IntTy::U32)) => "u32",
                Some(Ty::Int(IntTy::I32)) => "i32",
                // WGSL has no float atomics: its bits, changed by compare and exchange.
                Some(Ty::Float(FloatTy::F32)) => "f32",
                _ => {
                    return Err(NoGpu::new(
                        msg![
                            code("shader::Atomic"),
                            "s of anything but ",
                            code("u32"),
                            "s, ",
                            code("i32"),
                            "s or ",
                            code("f32"),
                            "s"
                        ],
                        reason(msg!["WGSL's atomics are 32 bits"]),
                    ));
                }
            };
            let name = self.unique(format!("atomic_{}", ident(path)));
            self.textures.insert(path.to_string(), name.clone());
            let held = if element == "f32" { "u32" } else { element };
            w.bound.push(format!(
                "var<storage, read_write> {name}: array<atomic<{held}>>"
            ));
            self.atomics.insert(name.clone(), element.to_string());
            self.uniform_node(path, ty, name, UniformKind::Member);
            return Ok(None);
        }
        // A scene the GPU traces rays through itself: an acceleration structure, which needs
        // WGSL's ray queries enabled. Only in a shader's copy for a GPU that has them: in the
        // other, left out, as the host leaves it unbound there.
        if self.is_lang(ty, LangStruct::Accelerated) {
            if !self.mir.ray_queries.contains(&self.entry) {
                self.uniform_node(path, ty, String::new(), UniformKind::Member);
                return Ok(None);
            }
            let name = self.unique(format!("scene_{}", ident(path)));
            self.textures.insert(path.to_string(), name.clone());
            w.bound.push(format!("var {name}: acceleration_structure"));
            self.ray_queries = true;
            self.uniform_node(path, ty, name, UniformKind::Member);
            return Ok(None);
        }
        // A buffer it writes any item of as well as reads: a storage buffer it writes, of words,
        // read and written as a kernel's own buffer is. A vertex shader can't write one.
        if self.is_lang(ty, LangStruct::Scattered) {
            if self.mir.stages.get(&self.entry) == Some(&som_lang::Stage::Vertex) {
                return Err(NoGpu::new(
                    msg![code("shader::Scattered"), " buffers in a vertex shader"],
                    reason(msg!["WebGPU only lets a kernel or a fragment shader write one"]),
                ));
            }
            let name = self.unique(format!("buf_{}", ident(path)));
            self.textures.insert(path.to_string(), name.clone());
            w.bound
                .push(format!("var<storage, read_write> {name}: array<u32>"));
            self.uniform_node(path, ty, name, UniformKind::Member);
            return Ok(None);
        }
        // A storage buffer, or a `Synced`'s copy on the GPU: used through a pointer to it.
        if self.is_lang(ty, LangStruct::Buffer) || self.is_lang(ty, LangStruct::Synced) {
            let name = self.unique(format!("buf_{}", ident(path)));
            self.textures.insert(path.to_string(), name.clone());
            // Items a multiple of 16 bytes: read 16 bytes at a time, in fewer, wider loads.
            let Ty::Struct(_, args) = self.mir.types.get(ty).clone() else {
                unreachable!("a buffer is a struct")
            };
            let words = match args.first() {
                Some(&item) => self.words(item).unwrap_or(0),
                None => 0,
            };
            let element = if words > 0 && words % 4 == 0 {
                self.wide.insert(name.clone());
                "vec4<u32>"
            } else {
                "u32"
            };
            w.bound
                .push(format!("var<storage, read> {name}: array<{element}>"));
            self.uniform_node(path, ty, name, UniformKind::Member);
            return Ok(None);
        }
        // A struct of the program's own: field by field, as `each_uniform` goes into it.
        if self.own_struct(ty) && depth < 16 {
            let Ty::Struct(def, args) = self.mir.types.get(ty).clone() else {
                unreachable!("own structs are structs")
            };
            let fields = self.mir.struct_def(def, &args).fields.clone();
            let mut made = std::collections::HashMap::new();
            for (i, (name, field)) in fields.into_iter().enumerate() {
                if self.is_unit(field) {
                    continue;
                }
                // As the texture's place is read: by the fields' own names.
                let at = format!("{path}.{name}");
                if let Some(value) = self.wgsl_leaf(w, field, &at, depth + 1)? {
                    made.insert(i, value);
                }
            }
            // Only buffers and atomics: each a global of its own, with no value to make.
            if self.holds_only_handles(ty, 0) {
                self.uniform_node(path, ty, String::new(), UniformKind::Struct);
                return Ok(None);
            }
            let name = self.ty(ty)?;
            let parts: Vec<String> = (self.members(ty)?.into_iter())
                .map(|(_, _, i)| made.remove(&i).expect("each member is made"))
                .collect();
            let value = match parts.is_empty() {
                true => format!("{name}(false)"),
                false => format!("{name}({})", parts.join(", ")),
            };
            self.uniform_node(path, ty, value.clone(), UniformKind::Struct);
            return Ok(Some(value));
        }
        let member = w.member(path);
        let at = format!("som_u.{member}");
        if self.scalar(ty)? == Some(Scalar::Bool) {
            w.members.push(self.member_line(&member, "u32"));
            let value = format!("({at} != 0u)");
            self.uniform_node(path, ty, value.clone(), UniformKind::Whole);
            return Ok(Some(value));
        }
        // A matrix: its columns 16 bytes apart, as `vec4`s, each made as long as its own.
        if self.is_lang(ty, LangStruct::Matrix)
            && let Ty::Struct(def, args) = self.mir.types.get(ty).clone()
        {
            let columns = self.mir.struct_def(def, &args).fields[0].1;
            let Ty::Array { element, len } = self.mir.types.get(columns).clone() else {
                unreachable!("a matrix's columns are an array")
            };
            let n = self.mir.types.len(len);
            let rows = self.native_vector(element).map_or(4, |(_, rows)| rows);
            w.members
                .push(self.member_line(&member, &format!("array<vec4<f32>, {n}>")));
            let swizzle = ["", "", ".xy", ".xyz", ""][rows as usize];
            let items: Vec<String> = (0..n).map(|i| format!("{at}[{i}]{swizzle}")).collect();
            let column_array = self.ty(columns)?;
            let name = self.ty(ty)?;
            let value = format!("{name}({column_array}({}))", items.join(", "));
            self.uniform_node(
                path,
                ty,
                value.clone(),
                UniformKind::Columns {
                    member: at,
                    swizzle,
                },
            );
            return Ok(Some(value));
        }
        // An array of structs: WGSL's own, its items laid out as structs are.
        if let Ty::Array { element, len } = self.mir.types.get(ty).clone()
            && self.element_fits(element, 0)
        {
            let n = self.mir.types.len(len);
            self.note_uniform_items(element, 0);
            let item = self.ty(element)?;
            w.members.push(self.member_line(
                &format!("@align(16) {member}"),
                &format!("array<{item}, {n}>"),
            ));
            self.uniform_node(path, ty, at.clone(), UniformKind::Member);
            return Ok(Some(at));
        }
        if let Ty::Array { element, len } = self.mir.types.get(ty).clone()
            && self.native_vector(ty).is_none()
        {
            let n = self.mir.types.len(len);
            let (scalar, size) = match (self.scalar(element)?, self.native_vector(element)) {
                (Some(scalar), _) => (scalar, 1),
                (None, Some(vector)) => vector,
                _ => unreachable!("uniforms that fit are arrays of numbers or vectors"),
            };
            // `vec3`s and `vec4`s are 16 bytes apart as they are.
            if size >= 3 {
                let native = self.ty(ty)?;
                w.members.push(self.member_line(&member, &native));
                self.uniform_node(path, ty, at.clone(), UniformKind::Member);
                return Ok(Some(at));
            }
            let slot = scalar.vector(4);
            w.members
                .push(self.member_line(&member, &format!("array<{slot}, {n}>")));
            let swizzle = if size == 1 { ".x" } else { ".xy" };
            let items: Vec<String> = (0..n).map(|i| format!("{at}[{i}]{swizzle}")).collect();
            let native = self.ty(ty)?;
            let value = format!("{native}({})", items.join(", "));
            self.uniform_node(
                path,
                ty,
                value.clone(),
                UniformKind::Slots {
                    member: at,
                    swizzle,
                },
            );
            return Ok(Some(value));
        }
        let native = self.ty(ty)?;
        w.members.push(self.member_line(&member, &native));
        self.uniform_node(path, ty, at.clone(), UniformKind::Member);
        Ok(Some(at))
    }

    /// For capture `index` of the closure being compiled, `name`, a `to` that doesn't copy:
    /// the parts of it the closure reads that do copy, as written, `g.camera`. Each is the
    /// shortest path of fields to a value that copies.
    fn copies_read(&self, index: usize, name: &str, to: TypeId) -> Vec<String> {
        let Some(body) = &self.mir.funcs[self.entry].body else {
            return Vec::new();
        };
        let env = Local::new(1);
        let mut found: Vec<String> = Vec::new();
        let mut note = |place: &Place| {
            let p = &place.projection;
            let reads_it = place.local == env
                && matches!(p.get(..3), Some([Projection::Deref, Projection::Field(k), Projection::Deref]) if *k == index);
            if !reads_it {
                return;
            }
            let mut ty = to;
            let mut path = name.to_string();
            for projection in &p[3..] {
                let Projection::Field(f) = *projection else {
                    return;
                };
                let Ty::Struct(def, args) = self.mir.types.get(ty) else {
                    return;
                };
                let s = self.mir.struct_def(*def, args);
                let Some((field_name, field_ty)) = s.fields.get(f) else {
                    return;
                };
                path = format!("{path}.{field_name}");
                ty = *field_ty;
                if self.mir.is_copy(ty) {
                    if !found.contains(&path) {
                        found.push(path);
                    }
                    return;
                }
            }
        };
        for block in body.blocks.iter() {
            for stmt in &block.stmts {
                if let StatementKind::Assign(place, rvalue) = &stmt.kind {
                    note(place);
                    for read in rvalue.places() {
                        note(read);
                    }
                }
            }
            if let TerminatorKind::Branch { condition, .. } = &block.terminator.kind
                && let Some(place) = condition.place()
            {
                note(place);
            }
        }
        found
    }

    /// Notes struct `ty`, at `prefix` among the uniforms, and those it holds, if it's one of
    /// the program's own: where their textures are read from.
    fn note_uniform_paths(&mut self, ty: TypeId, prefix: String, depth: usize) {
        // A struct of buffers a closure captures: read through the reference.
        let ty = match *self.mir.types.get(ty) {
            Ty::Ref { to, .. } if self.is_handle(to) => to,
            _ => ty,
        };
        if !self.own_struct(ty) || depth >= 16 {
            return;
        }
        match self.uniform_paths.get(&ty) {
            Some(Some(already)) if *already != prefix => {
                self.uniform_paths.insert(ty, None);
            }
            Some(_) => {}
            None => {
                self.uniform_paths.insert(ty, Some(prefix.clone()));
            }
        }
        let Ty::Struct(def, args) = self.mir.types.get(ty).clone() else {
            return;
        };
        for (name, field) in self.mir.struct_def(def, &args).fields.clone() {
            self.note_uniform_paths(field, format!("{prefix}{name}."), depth + 1);
        }
    }

    /// A struct of the program's own, as `@leaves` and `each_uniform` go into: not a
    /// type the language knows, not an enum.
    fn own_struct(&self, ty: TypeId) -> bool {
        let Ty::Struct(def, args) = self.mir.types.get(ty) else {
            return false;
        };
        if self.mir.lang_structs.contains_key(def) {
            return false;
        }
        let s = self.mir.struct_def(*def, args);
        s.variants.is_none() && !s.handle
    }

    /// Struct `ty`, an item of an array among the uniforms, and the structs it holds: noted to
    /// be declared aligned to 16.
    fn note_uniform_items(&mut self, ty: TypeId, depth: usize) {
        let Ty::Struct(def, args) = self.mir.types.get(ty).clone() else {
            return;
        };
        if depth > 16 || self.mir.lang_structs.contains_key(&def) {
            return;
        }
        self.uniform_items.insert(ty);
        for (_, field) in self.mir.struct_def(def, &args).fields.clone() {
            self.note_uniform_items(field, depth + 1);
        }
    }

    /// Whether `ty` can be an item of an array among the uniforms: a struct (not an
    /// enum) of numbers, vectors and matrices of them, and such structs; laid out as WGSL
    /// lays out a struct, which has no `bool`.
    fn element_fits(&self, ty: TypeId, depth: usize) -> bool {
        let Ty::Struct(def, args) = self.mir.types.get(ty).clone() else {
            return false;
        };
        if depth > 16 || self.mir.lang_structs.contains_key(&def) {
            return false;
        }
        let s = self.mir.struct_def(def, &args);
        if s.variants.is_some() || s.handle || s.name == "closure" {
            return false;
        }
        (s.fields.iter()).all(|&(_, t)| {
            self.is_unit(t)
                || matches!(
                    self.scalar(t),
                    Ok(Some(Scalar::Float | Scalar::Int | Scalar::Uint))
                )
                || matches!(
                    self.native_vector(t),
                    Some((Scalar::Float | Scalar::Int | Scalar::Uint, _))
                )
                || self.is_float_matrix(t)
                || self.element_fits(t, depth + 1)
        })
    }

    /// Whether `ty` can be a uniform the host sets: a number, `bool` or vector of numbers, an
    /// array of numbers or `f32` vectors, or a struct of those (set by each of its fields).
    /// Textures and buffers below the top too, each bound on its own.
    fn uniform_fits(&self, ty: TypeId, depth: usize) -> bool {
        if let Ok(Some(_)) = self.scalar(ty) {
            return true;
        }
        if let Some((scalar, _)) = self.native_vector(ty) {
            return matches!(scalar, Scalar::Float | Scalar::Int | Scalar::Uint);
        }
        // Below the top, where it's a uniform of its own.
        if self.is_handle(ty) {
            return depth > 0;
        }
        // A matrix's columns are `vec4<f32>`s among the uniforms, so one of `f64`s has none.
        if self.is_lang(ty, LangStruct::Matrix) {
            return self.is_float_matrix(ty);
        }
        match self.mir.types.get(ty).clone() {
            // Of numbers (more than 4: fewer is a vector) or of `f32` vectors.
            Ty::Array { element, .. } => {
                matches!(
                    self.scalar(element),
                    Ok(Some(Scalar::Float | Scalar::Int | Scalar::Uint))
                ) || matches!(self.native_vector(element), Some((Scalar::Float, _)))
                    || self.element_fits(element, depth + 1)
            }
            Ty::Struct(def, args) if depth < 16 && !self.mir.lang_structs.contains_key(&def) => {
                // As `@leaves` goes into them: the program's own, and a closure.
                let s = self.mir.struct_def(def, &args);
                s.variants.is_none()
                    && !s.handle
                    && (s.fields.iter())
                        .all(|(_, t)| self.is_unit(*t) || self.uniform_fits(*t, depth + 1))
            }
            _ => false,
        }
    }
}
