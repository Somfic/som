//! Compute kernels, and storage buffers (`shader::Buffer<T>`), in WGSL.
//!
//! A kernel runs once for each item of the buffer it fills: given the item's index (and its
//! uniforms), it gives the item. One that updates the buffer is also given the item as it
//! is, read from the same buffer: each only sees its own, so none waits on another. `cs_main`
//! calls it for every index below the buffer's length and stores what it gives.
//!
//! A buffer is declared as `array<u32>`, its items laid out as C lays them out, so the host
//! copies a som array in and out as it is. Each item is read and written word by word, by
//! a function made for it: `som_load_buf_particles(i * 5u)`. (Made for each buffer, since
//! WGSL can't pass a pointer to one to a function: a function taking one has a copy for each
//! buffer it's given, reading it where it's bound.) An item is made of 4-byte numbers (`f32`,
//! `i32`, `u32`) and `bool`s, in vectors, arrays, structs, enums and optionals, each read from
//! where C puts it: a `bool` is a byte of a word. Its size is a multiple of 4 bytes, so no two
//! items share a word, and a thread writing a `bool` into its item's word races no other.

use som_base::reason;
use som_base::message::code;
use som_base::msg;
use som_lang::LangStruct;
use som_mir::*;

use crate::{TALLIED, TALLIED_LEN, TALLIES, Translator};
use crate::entry::Main;
use crate::error::{NoGpu, Problem};
use crate::names::ident;
use crate::types::Scalar;

/// The buffer a kernel fills.
pub(crate) const OUT: &str = "som_out";

/// The uniform holding the width of the image a kernel fills, for each item's position.
pub(crate) const WIDTH: &str = "som_width";

/// The uniform holding how many times a kernel that gives nothing runs.
pub(crate) const COUNT: &str = "som_count";

/// Each thread's place in its group, and its group's place: what `shader::lane()` and
/// `shader::group()` read.
pub(crate) const LANE: &str = "som_lane";
pub(crate) const GROUP: &str = "som_group";

/// How many threads run together: each group of the dispatch, as `cs_main` declares it.
pub const WORKGROUP: u32 = 64;

impl Translator<'_> {
    pub(crate) fn compute(&mut self) -> Main {
        match self.try_compute() {
            Ok(main) => main,
            Err(problem) => {
                self.fail(self.entry, problem);
                Main::default()
            }
        }
    }

    fn try_compute(&mut self) -> Result<Main, Problem> {
        let func = &self.mir.funcs[self.entry];
        let span = crate::head(&func.span);
        let body = func.body.as_ref().expect("a kernel has a body");
        let shape = || {
            reason(msg![
                "a kernel takes the index of the item it returns, a ",
                code("usize"),
                ", or its position in an image, a ",
                code("Vec2i"),
                "; it may take the item as it is, to update it; and a ",
                code("&"),
                " to a struct of uniforms"
            ])
        };
        let ret = func.ret;
        let item =
            (self.words(ret)).map_err(|no| no.at(&span, msg!["it returns a ", self.ty_part(ret)]))?;
        // One that gives nothing runs for what it does, to `Atomic`s, `count` times.
        let gives = item > 0;
        self.runs_counted = !gives;
        let mut uniforms = None;
        let mut args = Vec::new();
        let mut index = false;
        let mut updates = false;
        for (i, &param) in func.params.iter().enumerate() {
            let param_span = body.locals[Local::new(i + 1)].span.clone();
            if self.is_unit(param) {
                continue;
            }
            let lent = match self.mir.types.get(param) {
                Ty::Ref { mutable: false, to }
                    if matches!(self.mir.types.get(*to), Ty::Struct(def, args)
                        if self.mir.struct_def(*def, args).variants.is_none()) =>
                {
                    Some(*to)
                }
                _ => None,
            };
            let position = (self.native_vector(param)).is_some_and(|v| v == (Scalar::Int, 2));
            if matches!(
                self.mir.types.get(param),
                Ty::Int(IntTy::USize | IntTy::U32)
            ) && !index
            {
                index = true;
                args.push(Arg::Index);
            } else if position && !index {
                index = true;
                self.position_width = true;
                args.push(Arg::Position);
            } else if param == ret && index && !updates && gives {
                updates = true;
                args.push(Arg::Item);
            } else if let Some(to) = lent
                && uniforms.replace(to).is_none()
            {
                args.push(Arg::Uniforms(i));
            } else {
                return Err(Problem {
                    message: msg!["a kernel can't take a ", self.ty_part(param)],
                    span: param_span,
                    label: msg!["this is a ", self.ty_part(param)],
                    notes: shape(),
                });
            }
        }

        self.uniforms = uniforms;
        let mut globals = self.uniform_fields(uniforms, &span)?;
        // The buffer filled: after every other binding.
        if gives {
            globals.push_str(&format!(
                "@group(0) @binding({}) var<storage, read_write> {OUT}: array<u32>;\n",
                self.bindings + 3
            ));
        }
        let mut texts = Vec::new();
        for arg in args {
            match arg {
                Arg::Index => texts.push("i".to_string()),
                Arg::Position => texts.push(format!(
                    "vec2<i32>(i32(i % som_u.{WIDTH}), i32(i / som_u.{WIDTH}))"
                )),
                Arg::Item => {
                    let load = self
                        .load(ret, OUT)
                        .map_err(|no| no.at(&span, msg!["it's given a ", self.ty_part(ret)]))?;
                    texts.push(format!("{load}(i * {item}u)"));
                }
                // Read where they are, not passed.
                Arg::Uniforms(i) => self.entry_bound.push((i, String::new())),
            }
        }
        let kernel = self.func_name(self.entry, &self.entry_bound.clone());
        let args = texts.join(", ");
        // Each thread's place in its group, and its group's, where any function can read them.
        globals.push_str(&format!(
            "var<private> {LANE}: u32;\nvar<private> {GROUP}: u32;\n"
        ));
        let head = format!(
            "@compute @workgroup_size({WORKGROUP})\nfn cs_main(@builtin(local_invocation_index) lane: u32, \
             @builtin(workgroup_id) group: vec3<u32>, @builtin(num_workgroups) groups: vec3<u32>) {{\n    \
             let wg = group.x + group.y * groups.x;\n    {LANE} = lane;\n    {GROUP} = wg;\n    let i = wg * {WORKGROUP}u + lane;\n"
        );
        // With `--profile`, its group's counters start from 0: not every GPU is asked to clear a group's memory.
        let head = match self.counting {
            true => format!(
                "{head}    for (var k = lane; k < {TALLIED_LEN}; k += {WORKGROUP}u) {{\n        \
                 atomicStore(&{TALLIED}[k], 0u);\n    }}\n    workgroupBarrier();\n"
            ),
            false => head,
        };
        // With `--profile`, its group's counters added to the host's at its end: once every
        // thread's done, so none returns before.
        let tallied = match self.counting {
            true => format!(
                "    workgroupBarrier();\n    for (var k = lane; k < {TALLIED_LEN}; k += {WORKGROUP}u) {{\n        \
                 atomicAdd(&{TALLIES}[k], atomicLoad(&{TALLIED}[k]));\n    }}\n"
            ),
            false => String::new(),
        };
        if !gives {
            let main = match self.counting {
                true => format!(
                    "{head}    if (i < som_u.{COUNT}) {{\n        {kernel}({args});\n    }}\n{tallied}}}\n"
                ),
                false => format!(
                    "{head}    if (i >= som_u.{COUNT}) {{\n        return;\n    }}\n    {kernel}({args});\n}}\n"
                ),
            };
            // Waiting at a barrier: each thread of the last group too, so all reach it.
            // A count of more than 65535 groups is dispatched in rows, and the last row has groups past the end: they do nothing, each thread together, so none is left at the barrier.
            let waiting = format!(
                "{head}    if (wg * {WORKGROUP}u >= som_u.{COUNT}) {{\n        return;\n    }}\n    {kernel}({args});\n{tallied}}}\n"
            );
            return Ok(Main {
                globals,
                main,
                waiting: Some(waiting),
            });
        }
        let store = self
            .store(ret)
            .map_err(|no| no.at(&span, msg!["it returns a ", self.ty_part(ret)]))?;
        let len = format!("arrayLength(&{OUT}) / {item}u");
        let main = match self.counting {
            true => format!(
                "{head}    if (i < {len}) {{\n        {store}(i * {item}u, {kernel}({args}));\n    }}\n{tallied}}}\n"
            ),
            false => format!(
                "{head}    if (i >= {len}) {{\n        return;\n    }}\n    {store}(i * {item}u, {kernel}({args}));\n}}\n"
            ),
        };
        let waiting = format!(
            "{head}    if (wg * {WORKGROUP}u >= {len}) {{\n        return;\n    }}\n    let item = {kernel}({args});\n    if (i < {len}) {{\n        {store}(i * {item}u, item);\n    }}\n{tallied}}}\n"
        );
        Ok(Main {
            globals,
            main,
            waiting: Some(waiting),
        })
    }

    /// How many 4-byte words a `ty` takes in a buffer, as C lays it out: or why it can't be
    /// in one.
    pub(crate) fn words(&mut self, ty: TypeId) -> Result<u32, NoGpu> {
        if self.is_unit(ty) {
            return Ok(0);
        }
        self.fits_buffer(ty, 0)?;
        let size = layout(self.mir, ty)
            .expect("a buffer's item has a layout")
            .size as u32;
        // Read and written a word at a time: an item sharing one with the next would race it.
        if size % 4 != 0 {
            return Err(NoGpu::new(
                msg![
                    "buffers of ",
                    code(self.display(ty)),
                    "s, ",
                    size.to_string(),
                    " bytes each"
                ],
                reason(msg![
                    "the GPU reads a buffer 4 bytes at a time, so its items are a multiple of 4 bytes"
                ]).advice(msg![
                    "give it a ",
                    code("u32"),
                    " or ",
                    code("f32"),
                    " too, or hold the ",
                    code("bool"),
                    "s as one"
                ]),
            ));
        }
        Ok(size / 4)
    }

    /// Whether a `ty` can be in a buffer: made of `bool`s and 4-byte numbers, in vectors,
    /// arrays, structs, enums and optionals.
    fn fits_buffer(&mut self, ty: TypeId, depth: usize) -> Result<(), NoGpu> {
        let shown = self.display(ty);
        let not = || {
            NoGpu::new(
                msg!["buffers of ", code(&shown), "s"],
                reason(msg![
                    "a buffer's items are made of ",
                    code("bool"),
                    "s and 4-byte numbers, ",
                    code("f32"),
                    ", ",
                    code("i32"),
                    " and ",
                    code("u32"),
                    ", laid out as the CPU has them (a ",
                    code("usize"),
                    " is 8 bytes there)"
                ]),
            )
        };
        if self.is_unit(ty) {
            return Ok(());
        }
        if depth > 16 {
            return Err(not());
        }
        match self.mir.types.get(ty).clone() {
            Ty::Bool | Ty::Float(FloatTy::F32) | Ty::Int(IntTy::I32 | IntTy::U32) => Ok(()),
            Ty::Array { element, .. } | Ty::Optional(element) => {
                self.fits_buffer(element, depth + 1)
            }
            Ty::Struct(def, args) => {
                let s = self.mir.struct_def(def, &args);
                let elsewhere = self.is_handle(ty) && !self.is_listed(ty);
                if s.handle || elsewhere || self.is_lang(ty, LangStruct::String) {
                    return Err(not());
                }
                if self.has_textures_bound(ty) {
                    return Err(NoGpu::new(
                        msg!["buffers of ", code(&shown), "s, which is also one of the uniforms"],
                        reason(msg![
                            "a texture among the uniforms is bound on its own, and one in a buffer isn't"]).advice(msg!["read both from \
                             the buffer, or have a struct for each"
                        ]),
                    ));
                }
                let fields: Vec<TypeId> = s.fields.iter().map(|&(_, t)| t).collect();
                for field in fields {
                    let bound = self.has_textures_bound(field);
                    self.fits_buffer(field, depth + 1).map_err(|no| if bound { no } else { not() })?;
                }
                Ok(())
            }
            _ => Err(not()),
        }
    }

    /// Each part of a `ty`'s offset in bytes, as `Projection::Field` counts them.
    fn offsets(&self, ty: TypeId) -> Vec<u32> {
        let layout = layout(self.mir, ty).expect("a buffer's item has a layout");
        layout
            .parts
            .into_iter()
            .map(|(_, offset)| offset as u32)
            .collect()
    }

    /// A `ty` read from byte `byte` on of the item at word `at` of buffer pointer `b`.
    fn read_words(&mut self, ty: TypeId, b: &str, byte: u32) -> Result<String, NoGpu> {
        let word = match self.reading_wide {
            true => format!("w{}.{}", byte / 16, ["x", "y", "z", "w"][(byte / 4 % 4) as usize]),
            false => format!("{b}[at + {}u]", byte / 4),
        };
        if let Some(scalar) = self.scalar(ty)? {
            return Ok(match scalar {
                Scalar::Float => format!("bitcast<f32>({word})"),
                Scalar::Int => format!("bitcast<i32>({word})"),
                // A byte of the word, 0 or 1.
                Scalar::Bool => format!("(extractBits({word}, {}u, 8u) != 0u)", byte % 4 * 8),
                Scalar::Uint => word,
            });
        }
        let name = self.ty(ty)?;
        let offsets = self.offsets(ty);
        let mut parts = Vec::new();
        match self.mir.types.get(ty).clone() {
            Ty::Array { element, len } => {
                for k in 0..self.mir.types.len(len) as usize {
                    parts.push(self.read_words(element, b, byte + offsets[k])?);
                }
            }
            // A `Vector`: its array.
            Ty::Struct(def, args) if self.native_vector(ty).is_some() => {
                let array = self.mir.struct_def(def, &args).fields[0].1;
                return self.read_words(array, b, byte);
            }
            // An enum's every field, wherever it is, of which only its variant's mean anything.
            Ty::Struct(..) | Ty::Optional(_) => {
                for (_, member_ty, i) in self.members(ty)? {
                    parts.push(self.read_words(member_ty, b, byte + offsets[i])?);
                }
            }
            _ => unreachable!("only these are in a buffer"),
        }
        Ok(format!("{name}({})", parts.join(", ")))
    }

    /// Statements writing `value`, a `ty`, to byte `byte` on of the item at word `at` of the
    /// kernel's buffer.
    fn write_words(
        &mut self,
        ty: TypeId,
        value: &str,
        byte: u32,
        lines: &mut Vec<String>,
    ) -> Result<(), NoGpu> {
        let word = format!("{}[at + {}u]", self.writing_to, byte / 4);
        if let Some(scalar) = self.scalar(ty)? {
            lines.push(match scalar {
                // Into its byte, the rest of the word as it is: the item's own, which no other
                // thread writes.
                Scalar::Bool => {
                    format!(
                        "    {word} = insertBits({word}, select(0u, 1u, {value}), {}u, 8u);",
                        byte % 4 * 8
                    )
                }
                Scalar::Uint => format!("    {word} = {value};"),
                _ => format!("    {word} = bitcast<u32>({value});"),
            });
            return Ok(());
        }
        let offsets = self.offsets(ty);
        match self.mir.types.get(ty).clone() {
            Ty::Array { element, len } => {
                for k in 0..self.mir.types.len(len) as usize {
                    self.write_words(element, &format!("{value}[{k}]"), byte + offsets[k], lines)?;
                }
            }
            Ty::Struct(def, args) if self.native_vector(ty).is_some() => {
                let array = self.mir.struct_def(def, &args).fields[0].1;
                self.write_words(array, value, byte, lines)?;
            }
            // An enum's tag and common fields, then only its variant's own fields: the
            // variants' share their place.
            Ty::Struct(def, args) if self.mir.struct_def(def, &args).variants.is_some() => {
                let s = self.mir.struct_def(def, &args);
                let own: Vec<bool> = s
                    .fields
                    .iter()
                    .map(|(name, _)| name.contains('.'))
                    .collect();
                let variants: Vec<Vec<usize>> = (0..s.variants.as_ref().map_or(0, Vec::len))
                    .map(|v| {
                        s.variant_fields(v)
                            .iter()
                            .copied()
                            .filter(|&i| own[i])
                            .collect()
                    })
                    .collect();
                let members = self.members(ty)?;
                let tag = &members
                    .iter()
                    .find(|m| m.2 == 0)
                    .expect("an enum has a tag")
                    .0;
                let tag = format!("{value}.{tag}");
                for (name, member_ty, i) in &members {
                    if !own[*i] {
                        self.write_words(
                            *member_ty,
                            &format!("{value}.{name}"),
                            byte + offsets[*i],
                            lines,
                        )?;
                    }
                }
                for (v, fields) in variants.iter().enumerate() {
                    if fields.is_empty() {
                        continue;
                    }
                    lines.push(format!("    if ({tag} == {v}u) {{"));
                    for (name, member_ty, i) in &members {
                        if fields.contains(i) {
                            self.write_words(
                                *member_ty,
                                &format!("{value}.{name}"),
                                byte + offsets[*i],
                                lines,
                            )?;
                        }
                    }
                    lines.push("    }".into());
                }
            }
            Ty::Struct(..) | Ty::Optional(_) => {
                for (name, member_ty, i) in self.members(ty)? {
                    self.write_words(
                        member_ty,
                        &format!("{value}.{name}"),
                        byte + offsets[i],
                        lines,
                    )?;
                }
            }
            _ => unreachable!("only these are in a buffer"),
        }
        Ok(())
    }

    /// The function reading a `ty` from buffer global `buffer`: `som_load_buf(at)`, made the
    /// first time it's wanted.
    fn load(&mut self, ty: TypeId, buffer: &str) -> Result<String, NoGpu> {
        if let Some(name) = self.loads.get(buffer) {
            return Ok(name.clone());
        }
        let words = self.words(ty)?;
        let native = self.ty(ty)?;
        // A wide buffer's item: its 16-byte parts loaded first, each whole, then taken apart.
        let wide = self.wide.contains(buffer);
        let mut parts = String::new();
        if wide {
            for j in 0..words / 4 {
                parts.push_str(&format!("    let w{j} = {buffer}[at + {j}u];\n"));
            }
        }
        self.reading_wide = wide;
        let value = self.read_words(ty, buffer, 0);
        self.reading_wide = false;
        let value = value?;
        let name = self.unique(format!("som_load_{}", ident(buffer)));
        let prototype = format!("fn {name}(at: u32) -> {native}");
        let definition = format!("{prototype} {{\n{parts}    return {value};\n}}\n");
        self.functions.push((prototype, definition));
        self.loads.insert(buffer.to_string(), name.clone());
        Ok(name)
    }

    /// The function writing a `ty` to the kernel's buffer: `som_store_T(at, value)`.
    fn store(&mut self, ty: TypeId) -> Result<String, NoGpu> {
        self.store_into(ty, OUT)
    }

    /// The function writing a `ty` to buffer global `buffer`, made the first time it's wanted.
    fn store_into(&mut self, ty: TypeId, buffer: &str) -> Result<String, NoGpu> {
        let key = format!("{buffer} store");
        if let Some(name) = self.loads.get(&key) {
            return Ok(name.clone());
        }
        let native = self.ty(ty)?;
        let mut lines = Vec::new();
        self.writing_to = buffer.to_string();
        let written = self.write_words(ty, "v", 0, &mut lines);
        self.writing_to = OUT.to_string();
        written?;
        let name = self.unique(format!("som_store_{}", ident(&native)));
        let prototype = format!("fn {name}(at: u32, v: {native})");
        let definition = format!("{prototype} {{\n{}\n}}\n", lines.join("\n"));
        self.functions.push((prototype, definition));
        self.loads.insert(key, name.clone());
        Ok(name)
    }

    /// `buffer.set(i, value)` in WGSL, of a `shader::Scattered`: `value`, a `ty`, made its item
    /// `index`.
    pub(crate) fn buffer_set(
        &mut self,
        ty: TypeId,
        buffer: &str,
        index: &str,
        value: &str,
    ) -> Result<String, NoGpu> {
        let store = self.store_into(ty, buffer)?;
        let words = self.words(ty)?;
        Ok(format!("{store}({index} * {words}u, {value})"))
    }

    /// The function changing an item of float `Atomic` global `atomic` by `op` (`add`, `sub`,
    /// `min` or `max`), made the first time it's wanted: WGSL has no float atomics, so it reads
    /// the item's bits, works out the new value, and swaps it in only if no other thread has
    /// changed it meanwhile, going round again if one has. It gives the value as it was.
    pub(crate) fn float_atomic(&mut self, atomic: &str, op: &str) -> String {
        let key = format!("{atomic} {op}");
        if let Some(name) = self.loads.get(&key) {
            return name.clone();
        }
        let new = match op {
            "add" => "old + v",
            "sub" => "old - v",
            "min" => "min(old, v)",
            _ => "max(old, v)",
        };
        let name = self.unique(format!("som_{op}_{}", ident(atomic)));
        let prototype = format!("fn {name}(i: u32, v: f32) -> f32");
        let definition = format!(
            "{prototype} {{\n    var bits = atomicLoad(&{atomic}[i]);\n    var old = bitcast<f32>(bits);\n    loop {{\n        \
             old = bitcast<f32>(bits);\n        \
             let swapped = atomicCompareExchangeWeak(&{atomic}[i], bits, bitcast<u32>({new}));\n        \
             if (swapped.exchanged) {{\n            break;\n        }}\n        \
             bits = swapped.old_value;\n    }}\n    return old;\n}}\n"
        );
        self.functions.push((prototype, definition));
        self.loads.insert(key, name.clone());
        name
    }

    /// The function tracing a ray through acceleration structure `scene` to the nearest
    /// triangle it meets, giving an `Intersection`, `ty`: declared the first time it's asked
    /// for. Every triangle is opaque, so the query commits each it meets on its own.
    pub(crate) fn ray_nearest(&mut self, scene: &str, ty: TypeId) -> Result<String, NoGpu> {
        let key = format!("{scene} nearest");
        if let Some(name) = self.loads.get(&key) {
            return Ok(name.clone());
        }
        let made = self.ty(ty)?;
        let parts: Vec<&str> = (self.members(ty)?.into_iter())
            .map(|(_, _, i)| match i {
                0 => "hit.kind == RAY_QUERY_INTERSECTION_TRIANGLE",
                1 => "hit.t",
                2 => "hit.instance_custom_data",
                3 => "hit.primitive_index",
                4 => "hit.barycentrics",
                _ => "hit.front_face",
            })
            .collect();
        let name = self.unique(format!("som_nearest_{}", ident(scene)));
        let prototype = format!(
            "fn {name}(origin: vec3<f32>, dir: vec3<f32>, near: f32, far: f32) -> {made}"
        );
        let definition = format!(
            "{prototype} {{\n    var q: ray_query;\n    \
             rayQueryInitialize(&q, {scene}, RayDesc(RAY_FLAG_FORCE_OPAQUE, 0xFFu, near, far, origin, dir));\n    \
             while (rayQueryProceed(&q)) {{}}\n    \
             let hit = rayQueryGetCommittedIntersection(&q);\n    \
             if (hit.kind != RAY_QUERY_INTERSECTION_TRIANGLE) {{\n        return {made}();\n    }}\n    \
             return {made}({});\n}}\n",
            parts.join(", ")
        );
        self.functions.push((prototype, definition));
        self.loads.insert(key, name.clone());
        Ok(name)
    }

    /// The function telling whether a ray meets any triangle of acceleration structure
    /// `scene`: the query ends at the first it meets.
    pub(crate) fn ray_any(&mut self, scene: &str) -> String {
        let key = format!("{scene} any");
        if let Some(name) = self.loads.get(&key) {
            return name.clone();
        }
        let name = self.unique(format!("som_any_{}", ident(scene)));
        let prototype =
            format!("fn {name}(origin: vec3<f32>, dir: vec3<f32>, near: f32, far: f32) -> bool");
        let definition = format!(
            "{prototype} {{\n    var q: ray_query;\n    \
             let flags = RAY_FLAG_FORCE_OPAQUE | RAY_FLAG_TERMINATE_ON_FIRST_HIT;\n    \
             rayQueryInitialize(&q, {scene}, RayDesc(flags, 0xFFu, near, far, origin, dir));\n    \
             while (rayQueryProceed(&q)) {{}}\n    \
             return rayQueryGetCommittedIntersection(&q).kind != RAY_QUERY_INTERSECTION_NONE;\n}}\n"
        );
        self.functions.push((prototype, definition));
        self.loads.insert(key, name.clone());
        name
    }

    /// `buffer.get(i)` in WGSL: `buffer`'s item `index`, a `ty`.
    pub(crate) fn buffer_get(
        &mut self,
        ty: TypeId,
        buffer: &str,
        index: &str,
    ) -> Result<String, NoGpu> {
        let load = self.load(ty, buffer)?;
        let units = self.units(ty, buffer)?;
        Ok(format!("{load}({index} * {units}u)"))
    }

    /// How many of `buffer`'s array elements an item of it, a `ty`, takes: its words, or for a
    /// wide buffer its 16-byte parts.
    pub(crate) fn units(&mut self, ty: TypeId, buffer: &str) -> Result<u32, NoGpu> {
        let words = self.words(ty)?;
        Ok(if self.wide.contains(buffer) { words / 4 } else { words })
    }
}

/// What a kernel's parameter is given.
enum Arg {
    Index,
    /// Its position in the image it fills: column and row.
    Position,
    /// The item as it is, to update.
    Item,
    /// The `&` to its uniforms, by the parameter's index.
    Uniforms(usize),
}
