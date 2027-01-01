named_enum! {
    /// The compiler's own `@` words. Any other `@name(…)` is a function called while
    /// compiling.
    pub enum Builtin {
        Impossible = "@impossible",
        Test = "@test",
        Draft = "@draft",
        For = "@for",
        If = "@if",
        Const = "@const",
        Requires = "@require",
        Contract = "@contract",
        Effect = "@effect",
        Unchanged = "@unchanged",
        Name = "@name",
        Leaves = "@leaves",
        Itself = "@itself",
        Fields = "@fields",
        PubFields = "@pub_fields",
        Attribute = "@attribute",
        Ident = "@ident",
        CType = "@c_type",
        Weak = "@weak",
        Parallel = "@parallel",
        Task = "@task",
        Variant = "@variant",
        /// The body of a function the compiler makes, one of [`BuiltinFunc`]: only in the
        /// standard library.
        Builtin = "@builtin",
    }
}

impl Builtin {
    /// What an editor shows for it. `None` for what isn't suggested on its own.
    pub fn doc(self) -> Option<&'static str> {
        Some(match self {
            Builtin::Impossible => {
                "A place the program can't get to, standing for a value of whatever type is \
                 expected there: `get(i) else @impossible`. If it's reached after all, it says \
                 where, then stops the program. As what a function gives, `fn stop() -> @impossible`: it \
                 never returns, and a call of it stands for a value of any type too."
            }
            Builtin::Test => {
                "On a line above a function: a test, run by `som test` and left out of the \
                 program otherwise. It takes nothing and gives nothing back; it passes unless it \
                 fails, at `assert`, `panic` or `@impossible`."
            }
            Builtin::Draft => {
                "On a line above a function, or `@draft file` first in a file for all that's in it: what can't \
                 be proven there is checked when the program runs, which stops where it doesn't \
                 hold. An index, a divisor, an integer that has to fit a narrower type, and the \
                 `@require`s of what it calls. For trying something out: without it, each of those is an \
                 error again."
            }
            Builtin::For => {
                "A loop settled while compiling: `@for i in 0..4 { s = s + v[i]; }` is the body \
                 four times over, with `i` 0, 1, 2 and 3. What it loops over has to be known \
                 while compiling: a range of known numbers, or an array literal."
            }
            Builtin::If => {
                "A choice made while compiling: `@if DEBUG { log(message); }`. Only the branch \
                 the condition picks is checked and compiled; the condition has to be known \
                 while compiling."
            }
            Builtin::Const => {
                "Worked out while compiling: a constant, `@const CELLS = COLS * ROWS;`, or a \
                 value where it's written, `@const first_primes()`."
            }
            Builtin::Name => {
                "In `@for f in T { … }`: the name of field `f` (or of variant `v`, going through \
                 an enum) as text, `\"x\"`. `print(\"{@name(f)} = {p.f}\")` shows each field."
            }
            Builtin::Leaves => {
                "In `@for f in @leaves(T) { … }`: `T`'s fields, going into those that are structs \
                 of the program's own (not the standard library's), so `f` is `camera.pos` and \
                 `@name(f)` is `\"camera.pos\"`. What a shader's uniforms are set from."
            }
            Builtin::Itself => {
                "In `@for t in @itself(T) { … }`: one copy of the body, for `T` itself, so `@attribute(t, Icon)` reads the type's own `@Icon(…)` even if it has no fields to @for over. \
                 `@name(t)` is the type's name."
            }
            Builtin::Fields => {
                "In `@for T in @Eq { impl Eq for T where T: @fields Eq { … } }`: \
                 a bound on `T`'s fields. It's a marked struct's or enum's implementation when \
                 every field's type has the trait (a raw pointer or a reference never does), \
                 unless the type has one of its own. The body goes through the fields with \
                 `@for f in T`."
            }
            Builtin::Attribute => {
                "Above a struct or a trait: it's an attribute, `@Range(0, 120)`, for what's named, \
                 `Struct`, `Enum` or `Field`: `@attribute(Field) struct Range { low: i32, high: i32 }`. \
                 Its fields are what it takes, in their order. `@for T in @Eq { impl Eq for T { … } }` gives \
                 each struct or enum marked `@Eq` the impls inside; one whose `where` its fields can't \
                 meet is an error at the mark, and is left out inside `@if T: @fields Hash { … }`. \
                 In `@for f in T { … }`, `@attribute(f, Range)` is what field `f` has above it, or `none`: \
                 `let r: Range? = @attribute(f, Range)`."
            }
            Builtin::PubFields => {
                "Like `@fields`, but only the fields seen from where the implementation is \
                 written count, and `@for f in T` in it goes through only those: for a trait \
                 that shows what it finds, so a type's private fields stay its own."
            }
            Builtin::Ident => {
                "In an `@for` around items: one name made of several, `@ident(a, b)` is `xy` where \
                 `a` is `x` and `b` is `y`; names, numbers and text joined. \
                 `@for (i, a) in [x, y] { pub prop @ident(a, a) = … }`."
            }
            Builtin::Effect => {
                "On a line above a method: how a property of `self` changes when it's called, \
                 for what the compiler knows of it. `@effect .len += 1` on `push`: what was \
                 known of `len` is known of it one more, so `list.push(x); list.at(0)` needs no \
                 check where `list.len` was known. Also `-= 1`, `= 0`, `= false`, and \
                 `+= 1 or more` where how much more isn't known."
            }
            Builtin::Unchanged => {
                "On a line above a method changing `self`: properties of it the method leaves as \
                 they were, which the compiler would otherwise forget. `@unchanged .len` on \
                 `swap`."
            }
            Builtin::Contract => {
                "What's always so. Above a struct, of each one: `@contract .len <= .mem.capacity`, \
                 known wherever one is given, checked where one is made and where a method \
                 changing one ends. Above a function, of what it gives, `result`: \
                 `@contract result < .capacity`, checked at each `return`, known where what it \
                 gives is put in a variable."
            }
            Builtin::CType => {
                "On a line above an extern function: its type as C declares it, \
                 `@c_type(\"void *(void *, const void *, unsigned long)\")`, so the prototype \
                 the C compiler sees is the C library's own. Written by the header importer."
            }
            Builtin::Weak => {
                "On a line above an extern function: the program links without it, as with an \
                 older version of its library, and its address is then null. Check before \
                 calling it: `if create_blas as * != mem::null() { … }`."
            }
            Builtin::Parallel => {
                "A loop over every core: `@parallel for x in &mut xs { *x *= 2.0 }` changes each \
                 value in its place, `for x, i in` with where it is. It's done when the loop ends. \
                 What it reads from around it has to be `Parallel`, and it can't change any of \
                 that. `parallel::map` makes a list the same way."
            }
            Builtin::Variant => {
                "Before an `if` or a `match` in a shader: a version of the shader is made for each \
                 way it goes, with only that way's code in it, so what isn't taken costs nothing. \
                 `@variant if u.shadows { … }`: what it goes by has to be a uniform, or a few with \
                 `!`, `&&` and `||`, as the version is picked before anything is drawn. On the CPU \
                 it's an `if` as any other."
            }
            Builtin::Task => {
                "A call done beside the program, on another core: `let mut task = @task build(3)`. \
                 `task.poll()` gives what it made, once it's done, and `none` until then; \
                 `task.finish()` waits for it. What it's given is moved in and holds no reference; \
                 share it with an `Arc`. Above a function, each call of it is one: \
                 `@task fn load(id: i32) -> Level` gives a `Task<Level>`."
            }
            Builtin::Requires | Builtin::Builtin => return None,
        })
    }
}

named_enum! {
    /// The standard library's functions whose body is `@builtin`, each by its path, a method's
    /// with its type. What the
    /// compiler does for each is in `som_mir::builtins`.
    pub enum BuiltinFunc {
        Panic = "som::panic",
        /// Both the `*` and the `*T`.
        Null = "som::mem::null",
        Zeroed = "som::mem::zeroed",
        Forget = "som::mem::forget",
        Reallocate = "som::mem::reallocate",
        SliceAt = "som::mem::slice_at",
        SliceAtMut = "som::mem::slice_at_mut",
        PointerIsNull = "som::mem::*T::is_null",
        PointerTake = "som::mem::*T::take",
        PointerPut = "som::mem::*T::put",
        PointerAt = "som::mem::*T::at",
        PointerAtMut = "som::mem::*T::at_mut",
        PointerFree = "som::mem::*T::free",
        PointerMany = "som::mem::*T::many",
        CountOwners = "som::mem::*T::owners",
        CountRetain = "som::mem::*T::retain",
        CountRelease = "som::mem::*T::release",
        SlotsCapacity = "som::mem::*[T]::capacity",
        Suspend = "som::coroutine::suspend",
        SizeOf = "som::mem::size_of",
        AlignOf = "som::mem::align_of",
        TypeId = "som::mem::type_id",
        TypeName = "som::mem::type_name",
        Vertex = "som::shader::vertex",
        Fragment = "som::shader::fragment",
        Compute = "som::shader::compute",
        VertexWithRayQueries = "som::shader::vertex_with_ray_queries",
        FragmentWithRayQueries = "som::shader::fragment_with_ray_queries",
        ComputeWithRayQueries = "som::shader::compute_with_ray_queries",
        EachUniform = "som::shader::each_uniform",
        Lane = "som::shader::lane",
        Group = "som::shader::group",
        Pixel = "som::shader::pixel",
        Instance = "som::shader::instance",
        Variant = "som::shader::variant",
        Barrier = "som::shader::barrier",
        Discard = "som::shader::discard",
        BufferGet = "som::shader::Buffer::get",
        BufferClamped = "som::shader::Buffer::clamped",
        SyncedGet = "som::shader::Synced::get",
        SyncedAt = "som::shader::Synced::at",
        ScatteredGet = "som::shader::Scattered::get",
        ScatteredClamped = "som::shader::Scattered::clamped",
        ScatteredSet = "som::shader::Scattered::set",
        ImageGet = "som::shader::Image::get",
        ImageSample = "som::shader::Image::sample",
        ImagePixel = "som::shader::Image::pixel",
        ImageUv = "som::shader::Image::uv",
        AtomicGet = "som::shader::Atomic::get",
        AtomicSet = "som::shader::Atomic::set",
        AtomicAdd = "som::shader::Atomic::add",
        AtomicSub = "som::shader::Atomic::sub",
        AtomicMin = "som::shader::Atomic::min",
        AtomicMax = "som::shader::Atomic::max",
        AtomicAnd = "som::shader::Atomic::and_bits",
        AtomicOr = "som::shader::Atomic::or_bits",
        AtomicXor = "som::shader::Atomic::xor_bits",
        AtomicExchange = "som::shader::Atomic::exchange",
        Shared = "som::shader::shared",
        SharedGet = "som::shader::Shared::get",
        SharedSet = "som::shader::Shared::set",
        AcceleratedNearest = "som::shader::Accelerated::nearest",
        AcceleratedAny = "som::shader::Accelerated::any",
    }
}

named_enum! {
    /// What a shader is, from what asked for it: `shader::vertex(f)`, `shader::fragment(f)` or
    /// `shader::compute(f)`.
    pub enum Stage {
        Vertex = "vertex",
        Fragment = "fragment",
        Compute = "compute",
    }
}
