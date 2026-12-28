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
    /// Gives a value whose every byte is zero.
    Zeroed,
    /// Does nothing with what it's given: not even drop it.
    Forget,
    /// The `*[T]` starting at the `*T` it's given, of as many slots as it's given.
    Slots,
    /// How many slots the `*[T]` it's lent has.
    Capacity,
    /// Where a coroutine stops: gone once they're split at each call of it.
    Suspend,
    /// Its body is this, of its parameters.
    Intrinsic(Intrinsic),
    /// Gives what this tells of its type parameter, worked out while compiling.
    Measure(Measure),
    /// Gives the WGSL of the shader it's passed, made while compiling: with `ray_queries`, for a
    /// GPU that has them.
    Shader { stage: Stage, ray_queries: bool },
    /// Its body goes through the uniforms of the type it's for.
    EachUniform,
    /// In a shader, a call of it is this. On the CPU it says it's only on the GPU, unless its
    /// body has something else for the CPU in an `@if GPU`.
    Gpu(Gpu),
}

/// What the GPU has in place of a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gpu {
    /// What only a shader knows.
    Value(GpuValue),
    /// The uniform it's given, as the version of the shader that's run has it.
    Variant,
    /// Waits for the rest of the thread's group.
    Barrier,
    /// Throws the pixel away.
    Discard,
    /// A buffer's item, at an index.
    Item,
    /// The same, or past the end the last.
    ItemClamped,
    /// The same as `Item`, as a reference.
    ItemLent,
    /// Makes a buffer's item a value.
    SetItem,
    Image(ImageRead),
    Atomic(AtomicOp),
    /// Memory a group's threads share.
    Shared,
    SharedItem,
    SetSharedItem,
    Ray(RayQuery),
}

/// What's known of the thread, pixel or vertex a shader is run for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuValue {
    Lane,
    Group,
    Pixel,
    Instance,
}

/// What an image tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageRead {
    /// The item at a position.
    Get,
    /// The item nearest a `uv`.
    Sample,
    /// Which pixel a `uv` is in.
    Pixel,
    /// Where a pixel's middle is, as a `uv`.
    Uv,
}

/// What's done to an item many threads change at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtomicOp {
    Get,
    Set,
    Add,
    Sub,
    Min,
    Max,
    And,
    Or,
    Xor,
    Exchange,
}

/// What a ray traced by the GPU itself gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RayQuery {
    Nearest,
    Any,
}

pub fn implementation(builtin: BuiltinFunc) -> Implementation {
    let shader = |stage, ray_queries| Implementation::Shader { stage, ray_queries };
    let gpu = Implementation::Gpu;
    match builtin {
        BuiltinFunc::Panic => Implementation::Panic,
        BuiltinFunc::Null | BuiltinFunc::Zeroed => Implementation::Zeroed,
        BuiltinFunc::Forget => Implementation::Forget,
        BuiltinFunc::Suspend => Implementation::Suspend,
        BuiltinFunc::Reallocate => Implementation::Intrinsic(Intrinsic::Resize),
        BuiltinFunc::SliceAt | BuiltinFunc::SliceAtMut => Implementation::Intrinsic(Intrinsic::View),
        BuiltinFunc::PointerIsNull => Implementation::Intrinsic(Intrinsic::IsNull),
        BuiltinFunc::PointerTake => Implementation::Intrinsic(Intrinsic::Take),
        BuiltinFunc::PointerPut => Implementation::Intrinsic(Intrinsic::Put),
        BuiltinFunc::PointerAt => Implementation::Intrinsic(Intrinsic::At),
        BuiltinFunc::PointerAtMut => Implementation::Intrinsic(Intrinsic::At),
        BuiltinFunc::PointerFree => Implementation::Intrinsic(Intrinsic::Free),
        BuiltinFunc::PointerMany => Implementation::Slots,
        BuiltinFunc::CountOwners => Implementation::Intrinsic(Intrinsic::Owners),
        BuiltinFunc::CountRetain => Implementation::Intrinsic(Intrinsic::Retain),
        BuiltinFunc::CountRelease => Implementation::Intrinsic(Intrinsic::Release),
        BuiltinFunc::SlotsCapacity => Implementation::Capacity,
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
        BuiltinFunc::Lane => gpu(Gpu::Value(GpuValue::Lane)),
        BuiltinFunc::Group => gpu(Gpu::Value(GpuValue::Group)),
        BuiltinFunc::Pixel => gpu(Gpu::Value(GpuValue::Pixel)),
        BuiltinFunc::Instance => gpu(Gpu::Value(GpuValue::Instance)),
        BuiltinFunc::Variant => gpu(Gpu::Variant),
        BuiltinFunc::Barrier => gpu(Gpu::Barrier),
        BuiltinFunc::Discard => gpu(Gpu::Discard),
        BuiltinFunc::BufferGet => gpu(Gpu::Item),
        BuiltinFunc::BufferClamped => gpu(Gpu::ItemClamped),
        BuiltinFunc::SyncedGet => gpu(Gpu::Item),
        BuiltinFunc::SyncedAt => gpu(Gpu::ItemLent),
        BuiltinFunc::ScatteredGet => gpu(Gpu::Item),
        BuiltinFunc::ScatteredClamped => gpu(Gpu::ItemClamped),
        BuiltinFunc::ScatteredSet => gpu(Gpu::SetItem),
        BuiltinFunc::ImageGet => gpu(Gpu::Image(ImageRead::Get)),
        BuiltinFunc::ImageSample => gpu(Gpu::Image(ImageRead::Sample)),
        BuiltinFunc::ImagePixel => gpu(Gpu::Image(ImageRead::Pixel)),
        BuiltinFunc::ImageUv => gpu(Gpu::Image(ImageRead::Uv)),
        BuiltinFunc::AtomicGet => gpu(Gpu::Atomic(AtomicOp::Get)),
        BuiltinFunc::AtomicSet => gpu(Gpu::Atomic(AtomicOp::Set)),
        BuiltinFunc::AtomicAdd => gpu(Gpu::Atomic(AtomicOp::Add)),
        BuiltinFunc::AtomicSub => gpu(Gpu::Atomic(AtomicOp::Sub)),
        BuiltinFunc::AtomicMin => gpu(Gpu::Atomic(AtomicOp::Min)),
        BuiltinFunc::AtomicMax => gpu(Gpu::Atomic(AtomicOp::Max)),
        BuiltinFunc::AtomicAnd => gpu(Gpu::Atomic(AtomicOp::And)),
        BuiltinFunc::AtomicOr => gpu(Gpu::Atomic(AtomicOp::Or)),
        BuiltinFunc::AtomicXor => gpu(Gpu::Atomic(AtomicOp::Xor)),
        BuiltinFunc::AtomicExchange => gpu(Gpu::Atomic(AtomicOp::Exchange)),
        BuiltinFunc::Shared => gpu(Gpu::Shared),
        BuiltinFunc::SharedGet => gpu(Gpu::SharedItem),
        BuiltinFunc::SharedSet => gpu(Gpu::SetSharedItem),
        BuiltinFunc::AcceleratedNearest => gpu(Gpu::Ray(RayQuery::Nearest)),
        BuiltinFunc::AcceleratedAny => gpu(Gpu::Ray(RayQuery::Any)),
    }
}
