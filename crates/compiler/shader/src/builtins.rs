//! What a call of each of the standard library's functions that the GPU has in its place is, in
//! WGSL: those `som_mir::builtins` says are a [`Gpu`].

use som_base::message::code;
use som_base::{Message, advice, msg, reason};
use som_lang::Stage;
use som_mir::builtins::{AtomicOp, Gpu, GpuValue, ImageRead, RayQuery};
use som_mir::*;

use crate::Translator;
use crate::body::Body;
use crate::error::Problem;

impl Body<'_> {
    /// A call of `callee`, which is `gpu`, with `args`.
    pub(crate) fn gpu_builtin(
        &mut self,
        t: &mut Translator,
        gpu: Gpu,
        callee: &Function,
        args: &[Operand],
    ) -> Result<String, Problem> {
        // Its reference stands for the uniform it's read from, not for a value.
        if let (Gpu::Variant, [value]) = (gpu, args) {
            return self.variant(t, value);
        }
        self.check_stage(t, gpu, callee)?;
        let texts = (args.iter())
            .map(|op| self.operand(t, op))
            .collect::<Result<Vec<_>, _>>()?;
        let ret = callee.ret;
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        Ok(match (gpu, &texts[..]) {
            (Gpu::Value(value), []) => match value {
                GpuValue::Lane => crate::compute::LANE,
                GpuValue::Group => crate::compute::GROUP,
                GpuValue::Pixel => crate::entry::PIXEL,
                GpuValue::Instance => crate::vertex::INSTANCE,
            }
            .to_string(),
            (Gpu::Barrier, []) => {
                t.waits = true;
                "workgroupBarrier()".to_string()
            }
            // Nothing of the pixel is drawn, or kept as the nearest.
            (Gpu::Discard, []) => "discard".to_string(),
            // Read word by word, by a function made for the buffer.
            (Gpu::Item, [buffer, index]) => self.item(t, callee, buffer, index)?,
            // Past the end the last: kept within the buffer by a `min`, not a branch, so the
            // read isn't held back behind a comparison. A buffer holds one item at least, as the
            // graphics library makes it.
            (Gpu::ItemClamped, [buffer, index]) => {
                let units = t.units(ret, buffer).map_err(|no| self.no_gpu(no, None))?;
                let index = format!("min({index}, arrayLength(&{buffer}) / {units}u - 1u)");
                self.item(t, callee, buffer, &index)?
            }
            // By the function storing its type there.
            (Gpu::SetItem, [buffer, index, value]) => (t
                .buffer_set(callee.params[2], buffer, index, value))
            .map_err(|no| self.no_gpu(no, None))?,
            (Gpu::Image(read), [image, at @ ..]) => self.image(t, read, callee, image, at)?,
            (Gpu::Atomic(op), [atomic, index, rest @ ..]) => {
                self.atomic(t, op, atomic, index, rest)?
            }
            (Gpu::SharedItem, [memory, index]) => format!("{memory}[{index}]"),
            (Gpu::SetSharedItem, [memory, index, value]) => format!("{memory}[{index}] = {value}"),
            (Gpu::Ray(query), [scene, origin, dir, near, far]) => {
                let helper = match query {
                    RayQuery::Nearest => (t.ray_nearest(scene, ret)).map_err(|no| self.no_gpu(no, None))?,
                    RayQuery::Any => t.ray_any(scene),
                };
                format!("{helper}({origin}, {dir}, {near}, {far})")
            }
            // Each stands for what it's of wherever its variable is used, found before any
            // statement is translated: here, it's not in a variable.
            (Gpu::ItemLent, _) => return Err(self.kept_reference()),
            (Gpu::Shared, _) => {
                return Err(Problem {
                    message: msg![code("Shared"), " memory that isn't in a variable of its own"],
                    span: self.span.clone(),
                    label: "made here".into(),
                    notes: advice(msg!["give it a name first, ", code("let tile: shader::Shared<f32, 64> = shader::shared()")]),
                });
            }
            (
                Gpu::Value(_)
                | Gpu::Variant
                | Gpu::Barrier
                | Gpu::Discard
                | Gpu::Item
                | Gpu::ItemClamped
                | Gpu::SetItem
                | Gpu::Image(_)
                | Gpu::Atomic(_)
                | Gpu::SharedItem
                | Gpu::SetSharedItem
                | Gpu::Ray(_),
                _,
            ) => unreachable!("`{}` doesn't take {} arguments", callee.name, args.len()),
        })
    }

    /// That this shader is one `gpu` works in.
    fn check_stage(&self, t: &Translator, gpu: Gpu, callee: &Function) -> Result<(), Problem> {
        let name = crate::short_fn(&callee.name);
        if let Gpu::Ray(_) = gpu
            && !t.mir.ray_queries.contains(&t.entry)
        {
            return Err(Problem {
                message: msg![code(name), " outside a GPU with ray queries"],
                span: self.span.clone(),
                label: "traced here".into(),
                notes: reason(msg![
                    "only a shader's copy for a GPU that has ray queries traces one: ask with ",
                    code("@if GPU_SUPPORTS_RAY_QUERIES { … }"),
                    ", which ",
                    code("shader::fragment_with_ray_queries"),
                    " compiles"
                ]),
            });
        }
        let (stage, why) = match gpu {
            Gpu::Discard => (Stage::Fragment, "only a fragment shader draws pixels to throw away"),
            Gpu::Value(GpuValue::Pixel) => {
                (Stage::Fragment, "only a fragment shader is run for each pixel of a draw")
            }
            Gpu::Value(GpuValue::Instance) => {
                (Stage::Vertex, "only a vertex shader is run for each instance of a draw")
            }
            Gpu::Value(GpuValue::Lane | GpuValue::Group) | Gpu::Barrier => {
                (Stage::Compute, "only a kernel's threads run in groups")
            }
            _ => return Ok(()),
        };
        if t.mir.stages.get(&t.entry) == Some(&stage) {
            return Ok(());
        }
        let outside = match stage {
            Stage::Vertex => " outside a vertex shader",
            Stage::Fragment => " outside a fragment shader",
            Stage::Compute => " outside a kernel",
        };
        Err(Problem {
            message: msg![code(format!("shader::{name}()")), outside],
            span: self.span.clone(),
            label: "called here".into(),
            notes: reason(why),
        })
    }

    /// The item `callee` gives, at `index` of `buffer`.
    fn item(
        &self,
        t: &mut Translator,
        callee: &Function,
        buffer: &str,
        index: &str,
    ) -> Result<String, Problem> {
        t.buffer_get(callee.ret, buffer, index).map_err(|no| {
            let name = crate::short_fn(&callee.name);
            let method = name.rsplit("::").next().unwrap_or_default();
            let what: Message = msg![code(format!("{method}(…)")), " returns a ", t.ty_part(callee.ret)];
            self.no_gpu(no, Some(what))
        })
    }

    /// `read` of `image`, at a `uv`, a pixel, or a column and a row. Its height is how many rows
    /// its buffer holds.
    fn image(
        &self,
        t: &mut Translator,
        read: ImageRead,
        callee: &Function,
        image: &str,
        at: &[&str],
    ) -> Result<String, Problem> {
        let width = (t.image_widths.get(image).cloned()).expect("an image is read where it's bound");
        // Its items' type, the `T` of the `&Image<T>` it's called on.
        let image_ty = match *t.mir.types.get(callee.params[0]) {
            Ty::Ref { to, .. } => to,
            _ => unreachable!("an image's method takes it by reference"),
        };
        let Ty::Struct(_, image_args) = t.mir.types.get(image_ty).clone() else {
            unreachable!("an image is a struct")
        };
        let words = t.words(image_args[0]).map_err(|no| self.no_gpu(no, None))?;
        let height = format!("(arrayLength(&{image}) / {words}u / {width})");
        Ok(match (read, at) {
            (ImageRead::Pixel, [uv]) => format!(
                "vec2<i32>(clamp(i32({uv}.x * f32({width})), 0, i32({width}) - 1), \
                 clamp(i32({uv}.y * f32({height})), 0, i32({height}) - 1))"
            ),
            (ImageRead::Uv, [p]) => format!(
                "vec2<f32>((f32({p}.x) + 0.5) / f32({width}), (f32({p}.y) + 0.5) / f32({height}))"
            ),
            (ImageRead::Sample, [uv]) => {
                // A float below 0 becomes 0 as a `u32`; past the far edge, the last.
                let x = format!("min(u32({uv}.x * f32({width})), {width} - 1u)");
                let y = format!("min(u32({uv}.y * f32({height})), {height} - 1u)");
                self.item(t, callee, image, &format!("({y} * {width} + {x})"))?
            }
            (ImageRead::Get, _) => {
                let (x, y) = match at {
                    [p] => (format!("{p}.x"), format!("{p}.y")),
                    [x, y] => (x.to_string(), y.to_string()),
                    _ => unreachable!("`get` takes a position, or a column and a row"),
                };
                // Past an edge, the item at it: the column within the row, the row within those
                // the buffer holds. The GPU's own bounds checks are off.
                let x = format!("min(u32(max({x}, 0)), {width} - 1u)");
                let y = format!("u32(max({y}, 0))");
                let index = format!("min({y} * {width} + {x}, arrayLength(&{image}) / {words}u - 1u)");
                self.item(t, callee, image, &index)?
            }
            (ImageRead::Pixel | ImageRead::Uv | ImageRead::Sample, _) => {
                unreachable!("takes a `uv` or a pixel")
            }
        })
    }

    /// Item `index` of `atomic` read or changed, whole: WGSL's atomic function on its element,
    /// given `value` if it takes one.
    fn atomic(
        &self,
        t: &mut Translator,
        op: AtomicOp,
        atomic: &str,
        index: &str,
        value: &[&str],
    ) -> Result<String, Problem> {
        let function = match op {
            AtomicOp::Get => "atomicLoad",
            AtomicOp::Set => "atomicStore",
            AtomicOp::Add => "atomicAdd",
            AtomicOp::Sub => "atomicSub",
            AtomicOp::Min => "atomicMin",
            AtomicOp::Max => "atomicMax",
            AtomicOp::And => "atomicAnd",
            AtomicOp::Or => "atomicOr",
            AtomicOp::Xor => "atomicXor",
            AtomicOp::Exchange => "atomicExchange",
        };
        let item = format!("&{atomic}[{index}]");
        let value = value.first();
        if t.atomics.get(atomic).is_none_or(|element| element != "f32") {
            return Ok(match value {
                Some(value) => format!("{function}({item}, {value})"),
                None => format!("{function}({item})"),
            });
        }
        // Floats, held as their bits.
        let Some(value) = value else {
            return Ok(format!("bitcast<f32>({function}({item}))"));
        };
        let by_swapping = match op {
            AtomicOp::Get => unreachable!("reading takes no value"),
            AtomicOp::Set => return Ok(format!("{function}({item}, bitcast<u32>({value}))")),
            AtomicOp::Exchange => {
                return Ok(format!("bitcast<f32>({function}({item}, bitcast<u32>({value})))"));
            }
            AtomicOp::Add => "add",
            AtomicOp::Sub => "sub",
            AtomicOp::Min => "min",
            AtomicOp::Max => "max",
            AtomicOp::And | AtomicOp::Or | AtomicOp::Xor => {
                let method = match op {
                    AtomicOp::And => "and_bits",
                    AtomicOp::Or => "or_bits",
                    _ => "xor_bits",
                };
                return Err(Problem {
                    message: msg![code(method), " of a float ", code("Atomic")],
                    span: self.span.clone(),
                    label: "its bits aren't a number's".into(),
                    notes: reason("a float's atomics add, take away, keep the smaller or larger, and swap"),
                });
            }
        };
        let helper = t.float_atomic(atomic, by_swapping);
        Ok(format!("{helper}({index}, {value})"))
    }
}
