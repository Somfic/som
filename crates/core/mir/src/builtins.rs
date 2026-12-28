//! What the compiler does for each function of the standard library whose body is `@builtin`:
//! the one place that says so. A [`BuiltinFunc`] left out here, or an [`Implementation`] a pass
//! leaves out, doesn't compile.

use som_lang::{BuiltinFunc, Stage};

use crate::{Intrinsic, Measure};

/// How a `@builtin` function is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Implementation {
    /// Stops the program, saying what it's given.
    Panic,
    /// Its body is this, of its parameters.
    Intrinsic(Intrinsic),
    /// Gives what this tells of its type parameter, worked out while compiling.
    Measure(Measure),
    /// Gives the WGSL of the shader it's passed, made while compiling: with `ray_queries`, for a
    /// GPU that has them.
    Shader { stage: Stage, ray_queries: bool },
    /// Its body goes through the uniforms of the type it's for.
    EachUniform,
    /// In a shader, a call of it is this. Only its `@if GPU` is `@builtin`.
    Gpu(GpuValue),
}

/// What only a shader knows, of the thread, pixel or vertex it's run for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuValue {
    Lane,
    Group,
    Pixel,
    Instance,
}

pub fn implementation(builtin: BuiltinFunc) -> Implementation {
    let shader = |stage, ray_queries| Implementation::Shader { stage, ray_queries };
    match builtin {
        BuiltinFunc::Panic => Implementation::Panic,
        BuiltinFunc::Reallocate => Implementation::Intrinsic(Intrinsic::Resize),
        BuiltinFunc::SliceAt | BuiltinFunc::SliceAtMut => Implementation::Intrinsic(Intrinsic::View),
        BuiltinFunc::SizeOf => Implementation::Measure(Measure::SizeOf),
        BuiltinFunc::AlignOf => Implementation::Measure(Measure::AlignOf),
        BuiltinFunc::TypeId => Implementation::Measure(Measure::TypeId),
        BuiltinFunc::TypeName => Implementation::Measure(Measure::TypeName),
        BuiltinFunc::Vertex => shader(Stage::Vertex, false),
        BuiltinFunc::Fragment => shader(Stage::Fragment, false),
        BuiltinFunc::Compute => shader(Stage::Compute, false),
        BuiltinFunc::VertexWithRayQueries => shader(Stage::Vertex, true),
        BuiltinFunc::FragmentWithRayQueries => shader(Stage::Fragment, true),
        BuiltinFunc::ComputeWithRayQueries => shader(Stage::Compute, true),
        BuiltinFunc::EachUniform => Implementation::EachUniform,
        BuiltinFunc::Lane => Implementation::Gpu(GpuValue::Lane),
        BuiltinFunc::Group => Implementation::Gpu(GpuValue::Group),
        BuiltinFunc::Pixel => Implementation::Gpu(GpuValue::Pixel),
        BuiltinFunc::Instance => Implementation::Gpu(GpuValue::Instance),
    }
}
