/// An enum whose variants each stand for a fixed name.
#[macro_export]
macro_rules! named_enum {
    ($(#[$meta:meta])* $vis:vis enum $Name:ident { $($(#[$vmeta:meta])* $Variant:ident = $text:literal),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
        $vis enum $Name { $($(#[$vmeta])* $Variant),* }

        impl $Name {
            pub const ALL: &'static [$Name] = &[$($Name::$Variant),*];

            pub const fn name(self) -> &'static str {
                match self { $($Name::$Variant => $text),* }
            }

            pub fn from_name(name: &str) -> Option<Self> {
                match name { $($text => Some($Name::$Variant),)* _ => None }
            }
        }
    };
}

named_enum! {
    pub enum LangTrait {
        Iterator = "Iterator",
        IterRef = "IterRef",
        IterMut = "IterMut",
        IterOwned = "IterOwned",
        From = "From",
        Eq = "Eq",
        Add = "Add",
        AddTo = "AddTo",
        Subtract = "Subtract",
        Multiply = "Multiply",
        Divide = "Divide",
        Negate = "Negate",
        Compare = "Compare",
        Drop = "Drop",
        Copy = "Copy",
        Share = "Share",
        Index = "Index",
        IndexMut = "IndexMut",
        Display = "Display",
        Collect = "Collect",
        /// What `T is enum` bounds by: every enum has it, built in, and nothing else does.
        Enum = "Enum",
        /// What `T is Integer` bounds by: every integer type has it, built in, `u8` to `u12`,
        /// and nothing else does.
        Integer = "Integer",
        /// `value as? T`: `T` if `value` is one, as its `downcast` says. A reference to an `any`
        /// has it built in, for a reference to any type the `any` can hold.
        Downcast = "Downcast",
        /// `value as T` of types the language doesn't convert itself: `T` from a `value`, as its
        /// `cast` says.
        Cast = "Cast",
        /// What more than one thread may use. A type is it by what it's made of; one with a raw
        /// pointer in it says so itself.
        Parallel = "Parallel",
        /// What holds no reference, so may outlive the function it's made in. A type is it by what
        /// it's made of.
        Owned = "Owned",
    }
}

impl LangTrait {
    /// Whether a type has it by what's in it, without an `impl`.
    pub fn is_by_contents(self) -> bool {
        matches!(self, LangTrait::Parallel | LangTrait::Owned)
    }

    /// The method the language calls on the trait's behalf.
    pub fn method(self) -> Option<&'static str> {
        Some(match self {
            LangTrait::Iterator => "next",
            LangTrait::IterRef => "iter",
            LangTrait::IterMut => "iter_mut",
            LangTrait::IterOwned => "into_iter",
            LangTrait::From => "from",
            LangTrait::Eq => "eq",
            LangTrait::Add => "add",
            LangTrait::AddTo => "add_to",
            LangTrait::Subtract => "subtract",
            LangTrait::Multiply => "multiply",
            LangTrait::Divide => "divide",
            LangTrait::Negate => "negate",
            LangTrait::Compare => "compare",
            LangTrait::Drop => "drop",
            LangTrait::Share => "share",
            LangTrait::Index => "at",
            LangTrait::IndexMut => "at_mut",
            LangTrait::Display => "display",
            LangTrait::Downcast => "downcast",
            LangTrait::Cast => "cast",
            LangTrait::Copy
            | LangTrait::Collect
            | LangTrait::Enum
            | LangTrait::Integer
            | LangTrait::Parallel
            | LangTrait::Owned => {
                return None;
            }
        })
    }

    /// The associated type the language reads: what an iterator gives, or makes.
    pub fn assoc_type(self) -> Option<&'static str> {
        Some(match self {
            LangTrait::Iterator | LangTrait::Index => "Item",
            LangTrait::IterRef | LangTrait::IterMut | LangTrait::IterOwned => "Iter",
            _ => return None,
        })
    }

    pub fn property(self) -> Option<&'static str> {
        match self {
            LangTrait::Display => Some("display_len"),
            LangTrait::Index => Some(crate::LEN),
            _ => None,
        }
    }

    pub fn is_operator(self) -> bool {
        matches!(
            self,
            LangTrait::Eq
                | LangTrait::Add
                | LangTrait::Subtract
                | LangTrait::Multiply
                | LangTrait::Divide
                | LangTrait::Compare
        )
    }

    pub fn operator_method(self) -> Option<&'static str> {
        self.method().filter(|_| self.is_operator())
    }

    /// Whether only the language calls its method, never a `value.method()` written out.
    pub fn called_implicitly(self) -> bool {
        self.is_operator() || matches!(self, LangTrait::Drop | LangTrait::Share | LangTrait::Negate)
    }
}

named_enum! {
    pub enum LangStruct {
        /// Holds a value that's never dropped on its own.
        Manual = "Manual",
        Rc = "Rc",
        /// An `Rc` more than one thread may use.
        Arc = "Arc",
        /// A job done beside the program. Dropped before it's started, it never is.
        Job = "Job",
        String = "string",
        Failure = "Failure",
        Location = "Location",
        /// `a..b` and `a..=b`: an iterator over the integers in it.
        Range = "Range",
        /// `[T; N]` as one value: on the GPU, a `vec2`, `vec3` or `vec4`.
        Vector = "Vector",
        /// `C` columns of `R`-number `Vector`s: as a uniform, of `f32`s, its columns 16 bytes apart.
        Matrix = "Matrix",
        /// What a fragment shader is given, drawn over a rectangle.
        Fragment = "Fragment",
        /// What a vertex shader gives: a position, and what its fragment shader takes.
        Vertex = "Vertex",
        /// A vertex shader and a fragment shader, both closures, asked for together: each takes
        /// both one's captures and the other's as its uniforms, so both read one buffer.
        Shaders = "Shaders",
        /// An image on the GPU a shader samples: a `texture_2d<f32>`.
        Texture = "Texture",
        /// A texture a kernel writes, a `texture_storage_2d` of its format: stored to, not read.
        Written = "Written",
        /// Pictures of the same size one on another, a `texture_2d_array<f32>`: a layer is sampled with
        /// a number, as a texture is with a position.
        TextureArray = "TextureArray",
        /// Six pictures that are the sides of a cube, a `texture_cube<f32>`: sampled with the way to
        /// look from its middle.
        Cube = "Cube",
        /// A texture of three dimensions, a `texture_3d<f32>`: sampled with a point in it.
        Volume = "Volume",
        /// A volume a kernel writes, a `texture_storage_3d` of its format: stored to, not read.
        WrittenVolume = "WrittenVolume",
        /// A depth picture a shader compares against, a `texture_depth_2d_array`: a shadow map.
        DepthMap = "DepthMap",
        /// A uniform's value, as `gpu::each_uniform` gives it to the host.
        Uniform = "Uniform",
        /// Items on the GPU, in a storage buffer: what a compute kernel fills, and a shader
        /// can read.
        Buffer = "Buffer",
        /// A `Buffer` of `width` × `height` items, row after row: kernels over it are given
        /// each item's position.
        Image = "Image",
        /// `u32`s or `i32`s on the GPU that many threads change at once, each change whole:
        /// an `array<atomic<T>>`.
        Atomic = "Atomic",
        /// A `Buffer` a kernel writes any item of as well as reads: a `var<storage, read_write>`
        /// of `u32`s.
        Scattered = "Scattered",
        /// Memory a group of a kernel's threads shares: a `var<workgroup>` array.
        Shared = "Shared",
        /// Items kept on both sides, an array on the CPU and its copy on the GPU: in a shader, a
        /// `Buffer`.
        Synced = "Synced",
        /// A scene's triangles as the GPU's own ray tracing finds them: an
        /// `acceleration_structure`, asked with WGSL's ray queries.
        Accelerated = "Accelerated",
        /// What `T!` is: `Ok(T)`, or `Failed(Error)`.
        Outcome = "Outcome",
        /// Why a `T!` failed: the value `fail` was given, whatever its type.
        Error = "Error",
        /// `(A, B)`, and so on to eight values: fields `0`, `1`, …, read as `pair[0]`.
        Tuple2 = "Tuple2",
        Tuple3 = "Tuple3",
        Tuple4 = "Tuple4",
        Tuple5 = "Tuple5",
        Tuple6 = "Tuple6",
        Tuple7 = "Tuple7",
        Tuple8 = "Tuple8",
    }
}

impl LangStruct {
    pub const TUPLES: [LangStruct; 7] = [
        LangStruct::Tuple2,
        LangStruct::Tuple3,
        LangStruct::Tuple4,
        LangStruct::Tuple5,
        LangStruct::Tuple6,
        LangStruct::Tuple7,
        LangStruct::Tuple8,
    ];

    /// The tuple of `len` values, if there's one that long.
    pub fn tuple(len: usize) -> Option<LangStruct> {
        Self::TUPLES.get(len.checked_sub(2)?).copied()
    }
}

named_enum! {
    pub enum LangFunc {
        Halt = "halt",
        /// `panic("why")`: says what failed and where the call is, then stops.
        Panic = "panic",
        /// Says what failed and where, when the program fails: before it halts.
        PrintFailure = "print_failure",
        ShareOptional = "share_optional",
        TestStart = "test_start",
        TestPassed = "test_passed",
        /// What a test gave, a `!`: it fails the test if it failed.
        TestOutcome = "test_outcome",
        TestSummary = "test_summary",
        /// What `let all: List<i32> = numbers.where(…)` calls to collect the values.
        CollectInto = "collect_into",
        /// What `numbers.where(…)` of values that copy wraps `numbers.iter()` in: copies.
        Copies = "copies",
        /// `gpu::vertex(f)`: a vertex shader's source in WGSL, made while compiling.
        Vertex = "vertex",
        /// `gpu::fragment(f)`: a fragment shader's source in WGSL, made while compiling.
        Fragment = "fragment",
        /// `gpu::each_uniform(&u, set)`: written by the compiler for each type of uniforms,
        /// a struct or a shader closure.
        EachUniform = "each_uniform",
        /// `mem::size_of<T>()`: how many bytes a `T` takes, as C lays it out.
        SizeOf = "size_of",
        /// `mem::align_of<T>()`: the multiple of bytes a `T` is placed at, as C lays it out.
        AlignOf = "align_of",
        /// `mem::type_id<T>()`: a number for `T`, the same for the same type.
        TypeId = "type_id",
        /// `mem::type_name<T>()`: `T` as it is written.
        TypeName = "type_name",
        /// `mem::reallocate(start, count)`: room for `count` `T`s, those at `start` moved there.
        Reallocate = "reallocate",
        /// `mem::slice_at(start, count)`: the `count` `T`s at `start`, lent.
        SliceAt = "slice_at",
        /// `mem::slice_at_mut(start, count)`: the same, to change them.
        SliceAtMut = "slice_at_mut",
        /// `gpu::compute(f)`: a compute kernel's source in WGSL, made while compiling.
        Compute = "compute",
        /// `gpu::fragment_with_ray_queries(f)`: `fragment(f)` for a GPU with ray queries, its
        /// `@if GPU_SUPPORTS_RAY_QUERIES`s taking their first branch.
        FragmentWithRayQueries = "fragment_with_ray_queries",
        /// `gpu::vertex_with_ray_queries(f)`: `vertex(f)` for a GPU with ray queries.
        VertexWithRayQueries = "vertex_with_ray_queries",
        /// `gpu::compute_with_ray_queries(f)`: `compute(f)` for a GPU with ray queries.
        ComputeWithRayQueries = "compute_with_ray_queries",
        /// `gpu::barrier()`: a kernel that reaches it runs for every thread of each group,
        /// those past the items it's given too, so what's said of its index doesn't hold.
        Barrier = "barrier",
        /// `fail value`: `value` made an `Error`.
        ErrorOf = "error_of",
        /// `fail "text"` in the `else` of a failure: the failure, saying what was being done.
        ErrorContext = "error_context",
        /// `fail value` in the `else` of a failure: `value` in its place, with it as the cause.
        ErrorCaused = "error_caused",
        /// What `fn main() -> !` exits with.
        MainExit = "main_exit",
        /// A failure as text: what `value?` in a `@const` stops compiling with.
        ErrorText = "error_text",
    }
}

named_enum! {
    pub enum LocationField {
        File = "file",
        Line = "line",
        Column = "column",
        Function = "function",
    }
}

named_enum! {
    pub enum FailureField {
        Message = "message",
        At = "at",
        Impossible = "impossible",
    }
}
