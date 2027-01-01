//! Types on the GPU: what each of the program's is in WGSL, and its values.

use som_base::{Notes, advice, reason};
use som_base::message::{code, ty as ty_part};
use som_base::msg;
use som_lang::LangStruct;
use som_mir::*;

use crate::Translator;
use crate::error::NoGpu;
use crate::names::{ident, member};

/// A WGSL scalar: what a number or `bool` is on the GPU.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Scalar {
    Bool,
    Int,
    Uint,
    Float,
}

impl Scalar {
    /// Its name in WGSL.
    pub fn name(self) -> &'static str {
        match self {
            Scalar::Bool => "bool",
            Scalar::Int => "i32",
            Scalar::Uint => "u32",
            Scalar::Float => "f32",
        }
    }

    /// The vector of `n` of them: `vec4<f32>`.
    pub fn vector(self, n: u64) -> String {
        format!("vec{n}<{}>", self.name())
    }
}

impl Translator<'_> {
    /// Whether `ty` holds nothing, so it isn't there on the GPU: `()`, a function by its name, and what a closure that captures only
    /// functions (or closures that capture nothing) has captured, or a `&` to that.
    pub(crate) fn is_unit(&self, ty: TypeId) -> bool {
        match self.mir.types.get(ty) {
            Ty::Unit | Ty::FnItem(..) => true,
            Ty::Ref { mutable: false, to } => {
                !matches!(self.mir.types.get(*to), Ty::Unit) && self.is_unit(*to)
            }
            Ty::Struct(def, args) => {
                let s = self.mir.struct_def(*def, args);
                s.name == "closure" && s.fields.iter().all(|&(_, field)| self.is_unit(field))
            }
            _ => false,
        }
    }

    /// `ty` as messages name it: without the modules, `Vector<4, f32>`.
    pub(crate) fn display(&self, ty: TypeId) -> String {
        crate::short(&self.mir.display_ty(ty))
    }

    /// The scalar `ty` is on the GPU, if it's a number or `bool` it has.
    pub(crate) fn scalar(&self, ty: TypeId) -> Result<Option<Scalar>, NoGpu> {
        Ok(Some(match self.mir.types.get(ty) {
            Ty::Bool => Scalar::Bool,
            Ty::Float(FloatTy::F32) => Scalar::Float,
            Ty::Int(IntTy::I32) => Scalar::Int,
            // Indexes are `usize`; on the GPU they're 32 bits.
            Ty::Int(IntTy::U32 | IntTy::USize) => Scalar::Uint,
            Ty::Float(FloatTy::F64) => {
                return Err(NoGpu::new(
                    code("f64"),
                    reason(msg!["its numbers are 32 bits"]).advice(msg!["use ", code("f32")]),
                ));
            }
            Ty::Int(int) => {
                let instead = if int.is_signed() { "i32" } else { "u32" };
                return Err(NoGpu::new(
                    code(int.name()),
                    reason(msg!["its integers are 32 bits"]).advice(msg!["use ", code(instead)]),
                ));
            }
            _ => return Ok(None),
        }))
    }

    /// `Vector<N, T>` with `N` from 2 to 4 and `T` a scalar: what WGSL has a vector type for.
    pub(crate) fn vector(&self, ty: TypeId) -> Option<(Scalar, u64)> {
        let Ty::Struct(def, args) = self.mir.types.get(ty) else {
            return None;
        };
        if self.mir.lang_structs.get(def) != Some(&LangStruct::Vector) {
            return None;
        }
        let s = self.mir.struct_def(*def, args);
        self.small_array(s.fields.first()?.1)
    }

    /// `Matrix<C, R, f32>`'s columns and rows, from 2 to 4 of each: what WGSL has a `matCxR<f32>` for.
    pub(crate) fn matrix(&self, ty: TypeId) -> Option<(u64, u64)> {
        let Ty::Struct(def, args) = self.mir.types.get(ty) else {
            return None;
        };
        if self.mir.lang_structs.get(def) != Some(&LangStruct::Matrix) {
            return None;
        }
        let s = self.mir.struct_def(*def, args);
        let Ty::Array { element, len } = self.mir.types.get(s.fields.first()?.1) else {
            return None;
        };
        let (scalar, rows) = self.native_vector(*element)?;
        let columns = self.mir.types.len(*len);
        (scalar == Scalar::Float && (2..=4).contains(&columns)).then_some((columns, rows))
    }

    /// Whether `ty` is a `Matrix` of `f32`s, however many columns it has.
    pub(crate) fn is_float_matrix(&self, ty: TypeId) -> bool {
        let Ty::Struct(def, args) = self.mir.types.get(ty) else {
            return false;
        };
        if self.mir.lang_structs.get(def) != Some(&LangStruct::Matrix) {
            return false;
        }
        let columns = self.mir.struct_def(*def, args).fields[0].1;
        let Ty::Array { element, .. } = self.mir.types.get(columns) else {
            return false;
        };
        matches!(self.native_vector(*element), Some((Scalar::Float, _)))
    }

    /// The functions that make `Matrix` `ty`, which has a `matCxR<f32>`, WGSL's own matrix, and
    /// back: declared the first time they're asked for.
    pub(crate) fn matrix_fns(&mut self, ty: TypeId) -> Result<(String, String), NoGpu> {
        if let Some(fns) = self.matrix_fns.get(&ty) {
            return Ok(fns.clone());
        }
        let (columns, rows) = self.matrix(ty).expect("asked of a matrix");
        let name = self.ty(ty)?;
        let Ty::Struct(def, args) = self.mir.types.get(ty) else {
            unreachable!("a matrix is a struct")
        };
        let field = member(&self.mir.struct_def(*def, args).fields[0].0);
        let native = format!("mat{columns}x{rows}<f32>");
        let to = self.unique(format!("{name}_native"));
        let from = self.unique(format!("{name}_from"));
        let each = |m: &str| -> Vec<String> { (0..columns).map(|k| format!("{m}[{k}]")).collect() };
        let theirs = each(&format!("m.{field}"));
        let ours = each("m");
        self.structs.push(format!(
            "fn {to}(m: {name}) -> {native} {{\n    return {native}({});\n}}\n\
             fn {from}(m: {native}) -> {name} {{\n    return {name}(array<vec{rows}<f32>, {columns}>({}));\n}}\n",
            theirs.join(", "),
            ours.join(", ")
        ));
        self.matrix_fns.insert(ty, (to.clone(), from.clone()));
        Ok((to, from))
    }

    /// `[T; N]` with `N` from 2 to 4 and `T` a scalar.
    fn small_array(&self, ty: TypeId) -> Option<(Scalar, u64)> {
        let Ty::Array { element, len } = self.mir.types.get(ty) else {
            return None;
        };
        let n = self.mir.types.len(*len);
        let scalar = self.scalar(*element).ok()??;
        (2..=4).contains(&n).then_some((scalar, n))
    }

    /// What's WGSL's own vector: a small array of numbers or `bool`s, `[f32; 4]` as `vec4<f32>`,
    /// and so a `Vector`, which is one. Indexing and building it are the same as an array's,
    /// and the shader's inputs and output need no converting.
    pub(crate) fn native_vector(&self, ty: TypeId) -> Option<(Scalar, u64)> {
        self.small_array(ty).or_else(|| self.vector(ty))
    }

    pub(crate) fn is_lang(&self, ty: TypeId, lang: LangStruct) -> bool {
        matches!(self.mir.types.get(ty), Ty::Struct(def, _) if self.mir.lang_structs.get(def) == Some(&lang))
    }

    /// The texel format of `shader::Written<T, S>` `ty`, as WGSL names it: from how `S` keeps it
    /// (`Byte`, `Half`, `Float`) and how many channels `T` is kept in, as wgpu makes the texture.
    /// What a `Texture` is read as: `f32`, or `i32` and `u32` where it keeps whole numbers (`shader::Sint` and `shader::Uint`), which a shader loads and doesn't sample.
    pub(crate) fn texture_scalar(&self, ty: TypeId) -> &'static str {
        let Ty::Struct(_, args) = self.mir.types.get(ty).clone() else {
            return "f32";
        };
        let kept = match args.get(1).map(|&s| self.mir.types.get(s).clone()) {
            Some(Ty::Struct(def, args)) => self.mir.struct_def(def, &args).name.rsplit("::").next().map(str::to_string),
            _ => None,
        };
        match kept.as_deref() {
            Some("Signed") => "i32",
            Some("Unsigned") => "u32",
            _ => "f32",
        }
    }

    /// The format a `Written` texture is stored to, as WGSL names it.
    fn written_format(&self, ty: TypeId) -> Result<&'static str, NoGpu> {
        let Ty::Struct(_, args) = self.mir.types.get(ty).clone() else {
            unreachable!("a Written is a struct")
        };
        let channels = match args.first().map(|&t| self.mir.types.get(t).clone()) {
            Some(Ty::Float(FloatTy::F32)) => 1,
            _ => match args.first().and_then(|&t| self.native_vector(t)) {
                Some((Scalar::Float, 2)) => 2,
                Some((Scalar::Float, 3 | 4)) => 4,
                _ => 0,
            },
        };
        let kept = match args.get(1).map(|&s| self.mir.types.get(s).clone()) {
            Some(Ty::Struct(def, args)) => self.mir.struct_def(def, &args).name.rsplit("::").next().map(str::to_string),
            _ => None,
        };
        Ok(match (kept.as_deref(), channels) {
            (Some("Byte"), 4) => "rgba8unorm",
            (Some("Half"), 4) => "rgba16float",
            (Some("Float"), 1) => "r32float",
            (Some("Float"), 2) => "rg32float",
            (Some("Float"), 4) => "rgba32float",
            _ => {
                return Err(NoGpu::new(
                    msg!["a ", code("shader::Written"), " texture of ", code(kept.unwrap_or_default())],
                    reason(msg!["a kernel writes four channels of bytes or halves, or floats"]),
                ));
            }
        })
    }

    /// The WGSL type of `ty`, declaring the structs it needs first.
    pub(crate) fn ty(&mut self, ty: TypeId) -> Result<String, NoGpu> {
        if let Some(scalar) = self.scalar(ty)? {
            return Ok(scalar.name().into());
        }
        if let Some((scalar, n)) = self.native_vector(ty) {
            return Ok(scalar.vector(n));
        }
        if self.is_lang(ty, LangStruct::Texture) && !self.is_listed(ty) {
            return Ok(format!("texture_2d<{}>", self.texture_scalar(ty)));
        }
        if self.is_lang(ty, LangStruct::Written) {
            return Ok(format!("texture_storage_2d<{}, write>", self.written_format(ty)?));
        }
        if self.is_lang(ty, LangStruct::DepthMap) {
            return Ok("texture_depth_2d_array".into());
        }
        if self.is_lang(ty, LangStruct::TextureArray) {
            return Ok("texture_2d_array<f32>".into());
        }
        if self.is_lang(ty, LangStruct::Cube) {
            return Ok("texture_cube<f32>".into());
        }
        if self.is_lang(ty, LangStruct::Volume) {
            return Ok("texture_3d<f32>".into());
        }
        if self.is_lang(ty, LangStruct::WrittenVolume) {
            return Ok(format!("texture_storage_3d<{}, write>", self.written_format(ty)?));
        }
        // WGSL can't pass a pointer to a buffer to a function (naga doesn't take
        // `unrestricted_pointer_parameters` yet): each buffer is read where it's named.
        if self.is_lang(ty, LangStruct::Buffer)
            || self.is_lang(ty, LangStruct::Synced)
            || self.is_lang(ty, LangStruct::Image)
            || self.is_lang(ty, LangStruct::Atomic)
            || self.is_lang(ty, LangStruct::Scattered)
            || self.is_lang(ty, LangStruct::Shared)
            || self.is_lang(ty, LangStruct::Accelerated)
        {
            return Err(NoGpu::new(
                msg![
                    code("shader::Buffer"),
                    "s and ",
                    code("shader::Image"),
                    "s passed around"
                ],
                advice(msg![
                    "read a buffer's items where it's captured, ",
                    code("cells.get(i)"),
                    ", and pass those"
                ]),
            ));
        }
        match self.mir.types.get(ty).clone() {
            Ty::Unit => Ok("void".into()),
            Ty::Struct(..) | Ty::Optional(_) => self.struct_ty(ty),
            Ty::Array { element, len } => {
                let n = self.mir.types.len(len);
                if n == 0 {
                    return Err(NoGpu::new("empty arrays", Notes::default()));
                }
                Ok(format!("array<{}, {n}>", self.ty(element)?))
            }
            Ty::Str | Ty::CStr => Err(NoGpu::new("text", Notes::default())),
            Ty::Char => Err(NoGpu::new(code("char"), Notes::default())),
            Ty::Pointer | Ty::Ptr(_) | Ty::PtrSlice(_) => Err(NoGpu::new("pointers", Notes::default())),
            Ty::Slice(_) => Err(NoGpu::new(
                "slices",
                advice("use an array, whose length is known while compiling"),
            )),
            Ty::Ref { to, .. } if matches!(self.mir.types.get(to), Ty::Slice(_) | Ty::Str) => {
                self.ty(to)
            }
            Ty::Ref { .. } => Err(NoGpu::new(
                "references to keep",
                reason(msg![
                    "a shader can pass a ",
                    code("&"),
                    " to a function, and nothing else"
                ]),
            )),
            Ty::Fn { .. } | Ty::FnItem(..) | Ty::Closure(..) => Err(NoGpu::new(
                "function values",
                advice("call the function by its name"),
            )),
            other => unreachable!("lowered code has concrete types: {other:?}"),
        }
    }

    /// `ty`'s members, as WGSL has them: each one's name, type and index among the MIR
    /// fields. `()` members aren't there.
    pub(crate) fn members(&mut self, ty: TypeId) -> Result<Vec<(String, TypeId, usize)>, NoGpu> {
        let mut enum_ = false;
        let fields: Vec<(String, TypeId)> = match self.mir.types.get(ty).clone() {
            Ty::Struct(def, args) => {
                let s = self.mir.struct_def(def, &args);
                if s.handle {
                    return Err(NoGpu::new(
                        msg![code(&s.name), ", which only C sees inside"],
                        Notes::default(),
                    ));
                }
                enum_ = s.variants.is_some();
                s.fields.clone()
            }
            Ty::Optional(inner) => {
                vec![("has".into(), self.mir.types.bool), ("value".into(), inner)]
            }
            other => unreachable!("only structs have members: {other:?}"),
        };
        // The uniforms' textures and buffers are globals of their own.
        // Numbered first: an index is among all the MIR fields.
        let textures_apart = self.uniform_paths.contains_key(&ty);
        let mut members: Vec<(String, TypeId, usize)> = fields
            .into_iter()
            .enumerate()
            .filter(|(_, (_, t))| !(textures_apart && self.is_handle(*t)))
            .filter(|(_, (_, t))| !self.is_unit(*t))
            .map(|(i, (name, t))| (member(&name), t, i))
            .collect();
        // An enum's layout is the GPU's own (one can't be in a buffer or the uniforms): the
        // most aligned first, so there's no gap to pad. Metal can't have a constant with
        // padding before a packed `vec3` (see `validate::metal_breaks`), which an enum's tag
        // before its vectors would make.
        if enum_ {
            members.sort_by_key(|&(_, t, _)| std::cmp::Reverse(self.alignment(t)));
        }
        Ok(members)
    }

    /// How `ty`'s members are aligned in WGSL, roughly: a struct or array as the most.
    fn alignment(&self, ty: TypeId) -> u32 {
        match self.vector(ty).or_else(|| self.small_array(ty)) {
            Some((_, 2)) => 8,
            Some(_) => 16,
            None if matches!(self.scalar(ty), Ok(Some(_))) => 4,
            None => 16,
        }
    }

    /// The name of WGSL member `index` of `ty`.
    pub(crate) fn member_name(&mut self, ty: TypeId, index: usize) -> Result<String, NoGpu> {
        let members = self.members(ty)?;
        Ok((members.into_iter())
            .find(|(_, _, i)| *i == index)
            .map(|(name, ..)| name)
            .expect("a field that's read is there"))
    }

    fn struct_ty(&mut self, ty: TypeId) -> Result<String, NoGpu> {
        if let Some(name) = self.struct_names.get(&ty) {
            return Ok(name.clone());
        }
        let base = match self.mir.types.get(ty).clone() {
            Ty::Struct(def, args) => ident(&self.mir.struct_def(def, &args).name),
            Ty::Optional(inner) => format!("Optional_{}", ident(&self.ty(inner)?)),
            _ => unreachable!("only these are structs"),
        };
        if self.is_lang(ty, LangStruct::String) {
            return Err(NoGpu::new("text", Notes::default()));
        }
        let mut lines = Vec::new();
        for (name, member_ty, _) in self.members(ty)? {
            if self.is_handle(member_ty) && !self.is_listed(member_ty) {
                return Err(NoGpu::new(
                    msg!["a ", code(self.display(member_ty)), " inside a struct"],
                    reason(msg![
                        "a texture is a field of the shader's uniforms, and passed to functions as a ",
                        code("&Texture")
                    ]),
                ));
            }
            // Said of the struct: what it holds is likely out of sight.
            let t = self.ty(member_ty).map_err(|inner| {
                let mut notes = reason(msg![code(self.display(ty)), " holds ", inner.what]);
                notes.reasons.extend(inner.notes.reasons);
                notes.advice.extend(inner.notes.advice);
                NoGpu::new(code(self.display(ty)), notes)
            })?;
            lines.push(self.member_line(&name, &t));
        }
        // WGSL has no empty structs.
        if lines.is_empty() {
            lines.push(self.member_line("nothing", "bool"));
        }
        // In a uniform buffer: a struct among its members starts 16 bytes on, and the last
        // member is long enough that the struct is a multiple of 16, as an array's items are.
        if self.uniform_items.contains(&ty) {
            let members = self.members(ty)?;
            let mut end: u32 = 0;
            let mut last: u32 = 0;
            for (k, (_, member_ty, _)) in members.iter().enumerate() {
                let (size, align) = self.uniform_size_align(*member_ty);
                let at = end.div_ceil(align) * align;
                if self.uniform_items.contains(member_ty) {
                    lines[k] = format!("    @align(16) {}", lines[k].trim_start());
                }
                last = at;
                end = at + size;
            }
            if !members.is_empty() {
                let k = members.len() - 1;
                let size = end.div_ceil(16) * 16 - last;
                lines[k] = format!("    @size({size}) {}", lines[k].trim_start());
            }
        }
        let name = self.unique(base);
        let declared = self.struct_text(&name, &lines);
        self.structs.push(declared);
        self.struct_names.insert(ty, name.clone());
        Ok(name)
    }

    /// Member `name` of type `ty`, as a line of a struct.
    /// How many bytes `ty` takes in a uniform buffer, and what it's aligned to: as WGSL lays
    /// out the members of a struct in an array among the uniforms.
    pub(crate) fn uniform_size_align(&mut self, ty: TypeId) -> (u32, u32) {
        if let Some((_, n)) = self.native_vector(ty) {
            return match n {
                2 => (8, 8),
                3 => (12, 16),
                _ => (16, 16),
            };
        }
        if self.is_lang(ty, LangStruct::Matrix)
            && let Ty::Struct(def, args) = self.mir.types.get(ty).clone()
            && let Ty::Array { element, len } = self
                .mir
                .types
                .get(self.mir.struct_def(def, &args).fields[0].1)
                .clone()
        {
            let column = if self
                .native_vector(element)
                .is_some_and(|(_, rows)| rows == 2)
            {
                8
            } else {
                16
            };
            return (column * self.mir.types.len(len) as u32, column);
        }
        if self.uniform_items.contains(&ty) {
            let members = self.members(ty).unwrap_or_default();
            let mut end: u32 = 0;
            for (_, member_ty, _) in members {
                let (size, align) = self.uniform_size_align(member_ty);
                end = end.div_ceil(align) * align + size;
            }
            return (end.div_ceil(16) * 16, 16);
        }
        (4, 4)
    }

    pub(crate) fn member_line(&self, name: &str, ty: &str) -> String {
        format!("    {name}: {ty},")
    }

    /// Struct `name` with member `lines`, declared.
    pub(crate) fn struct_text(&self, name: &str, lines: &[String]) -> String {
        format!("struct {name} {{\n{}\n}}\n", lines.join("\n"))
    }

    /// `ty`'s value with every byte zero: `0`, `false`, or a struct or array of those.
    pub(crate) fn zero(&mut self, ty: TypeId) -> Result<String, NoGpu> {
        match self.scalar(ty)? {
            Some(scalar) => Ok(self.zero_scalar(scalar).into()),
            // WGSL's constructors with nothing given are zero.
            None => Ok(format!("{}()", self.ty(ty)?)),
        }
    }

    /// Constant `c` in WGSL: a struct or array `@const` by its name, declared once at the
    /// top (`const BALLS: array<Ball, 3> = …;`), so it isn't made again at each use.
    pub(crate) fn constant(&mut self, c: &Const) -> Result<String, NoGpu> {
        match self.declared(c)? {
            Some(name) => Ok(name),
            None => self.value(c),
        }
    }

    /// The name `c` is declared by, if it's a struct or array `@const`.
    pub(crate) fn declared(&mut self, c: &Const) -> Result<Option<String>, NoGpu> {
        let declared = match *self.mir.types.get(c.ty) {
            Ty::Array { .. } => true,
            Ty::Struct(..) => self.vector(c.ty).is_none(),
            _ => false,
        };
        let init = match &c.kind {
            ConstKind::Pending(init) => Some(*init),
            ConstKind::Aggregate(_) => (self.mir.consts.iter())
                .find(|(_, v)| *v == c.kind)
                .map(|(init, _)| *init),
            _ => None,
        };
        match init {
            Some(init) if declared => self.declared_const(init, c).map(Some),
            _ => Ok(None),
        }
    }

    fn declared_const(&mut self, init: FuncId, c: &Const) -> Result<String, NoGpu> {
        if let Some(name) = self.const_names.get(&init) {
            return Ok(name.clone());
        }
        let value = self.value(c)?;
        let ty = self.ty(c.ty)?;
        // `@const BALLS`, as it's named where it's declared: `BALLS`.
        let full = &self.mir.funcs[init].name;
        let full = full
            .strip_prefix(som_lang::Builtin::Const.name())
            .map_or(full.as_str(), str::trim_start);
        let base: String = (full.rsplit("::").next().unwrap_or(full).chars())
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || ch == '_' {
                    ch
                } else {
                    '_'
                }
            })
            .collect();
        let name = self.unique(base);
        let keyword = if self.private.contains(&init) {
            "var<private>"
        } else {
            "const"
        };
        self.consts
            .push(format!("{keyword} {name}: {ty} = {value};"));
        self.const_names.insert(init, name.clone());
        Ok(name)
    }

    /// Constant `c`'s value in WGSL, written out.
    fn value(&mut self, c: &Const) -> Result<String, NoGpu> {
        match &c.kind {
            ConstKind::Int(n) => Ok(match self.scalar(c.ty)? {
                Some(Scalar::Uint) => format!("{}u", *n as u32),
                Some(Scalar::Float) => float(*n as f64)?,
                _ => {
                    let n = *n as i32;
                    match n {
                        i32::MIN => "(-2147483647 - 1)".into(),
                        n if n < 0 => format!("({n})"),
                        n => n.to_string(),
                    }
                }
            }),
            ConstKind::Float(x) => float(*x),
            ConstKind::Bool(b) => Ok(b.to_string()),
            ConstKind::Unit => Ok(String::new()),
            ConstKind::Zeroed => self.zero(c.ty),
            ConstKind::Aggregate(parts) => self.aggregate(c.ty, parts),
            ConstKind::Str(_) | ConstKind::Bytes(_) => Err(NoGpu::new("text", Notes::default())),
            ConstKind::Func(_) => Err(NoGpu::new(
                "function values",
                advice("call the function by its name"),
            )),
            ConstKind::Pending(init) => {
                let work_out = &mut self.work_out;
                let value = (self.worked_out.entry(*init))
                    .or_insert_with(|| work_out(*init))
                    .clone();
                match value {
                    Some(kind) => self.value(&Const { kind, ty: c.ty }),
                    None => {
                        self.unknown = true;
                        self.zero(c.ty)
                    }
                }
            }
        }
    }

    fn aggregate(&mut self, ty: TypeId, parts: &[Const]) -> Result<String, NoGpu> {
        // A `Vector` is its one field.
        if self.vector(ty).is_some() {
            return self.value(&parts[0]);
        }
        let name = self.ty(ty)?;
        if matches!(self.mir.types.get(ty), Ty::Array { .. }) {
            let parts = (parts.iter())
                .map(|p| self.value(p))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(format!("{name}({})", parts.join(", ")));
        }
        let members = self.members(ty)?;
        if members.is_empty() {
            return Ok(format!("{name}(false)"));
        }
        let parts = (members.into_iter())
            .map(|(_, _, i)| self.value(&parts[i]))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(format!("{name}({})", parts.join(", ")))
    }

    fn zero_scalar(&self, scalar: Scalar) -> &'static str {
        match scalar {
            Scalar::Bool => "false",
            Scalar::Int => "0",
            Scalar::Uint => "0u",
            Scalar::Float => "0.0",
        }
    }

    /// The type `ty` names in messages.
    pub(crate) fn ty_part(&self, ty: TypeId) -> som_base::message::Part {
        ty_part(self.display(ty))
    }
}

/// A float literal WGSL reads: always with a `.` or an exponent.
fn float(x: f64) -> Result<String, NoGpu> {
    if !x.is_finite() {
        return Err(NoGpu::new(
            "constants that aren't finite",
            advice("work out infinity or NaN when the shader runs"),
        ));
    }
    let text = format!("{:?}", x as f32);
    let text = if text.contains(['.', 'e']) {
        text
    } else {
        format!("{text}.0")
    };
    Ok(match x < 0.0 {
        true => format!("({text})"),
        false => text,
    })
}
