named_enum! {
    /// The compiler's own `@` words. Any other `@name(…)` is a function called while
    /// compiling.
    pub enum Builtin {
        Unreachable = "@unreachable",
        Fail = "@fail",
        Test = "@test",
        For = "@for",
        If = "@if",
        Const = "@const",
        Requires = "@require",
        Contract = "@contract",
        Effect = "@effect",
        Unchanged = "@unchanged",
        Vertex = "@vertex",
        Fragment = "@fragment",
        Compute = "@compute",
        Name = "@name",
        Leaves = "@leaves",
        Itself = "@itself",
        Annotation = "@annotation",
        Fields = "@fields",
        PubFields = "@pub_fields",
        Attribute = "@attribute",
        Ident = "@ident",
        CType = "@c_type",
        Weak = "@weak",
    }
}

impl Builtin {
    /// What an editor shows for it. `None` for what isn't suggested on its own.
    pub fn doc(self) -> Option<&'static str> {
        Some(match self {
            Builtin::Unreachable => {
                "A place the program can't get to, standing for a value of whatever type is \
                 expected there: `get(i) else @unreachable`. If it's reached after all, it says \
                 where, then stops the program."
            }
            Builtin::Fail => {
                "Stops with a message: `@fail \"no room\"`. When the program runs, it says what \
                 failed and where, then stops it; in a `@const`, it's an error while compiling. \
                 Like `@unreachable`, it stands for a value of whatever type is expected there."
            }
            Builtin::Test => {
                "On a line above a function: a test, run by `som test` and left out of the \
                 program otherwise. It takes nothing and gives nothing back; it passes unless it \
                 fails, at `assert`, `@fail` or `@unreachable`."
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
            Builtin::Vertex => {
                "On a line above a function: a vertex shader, run on the GPU for each corner of \
                 what's drawn. It takes a struct of the corner's numbers, and may take a `&` to a \
                 struct of uniforms; it gives a `gpu::Vertex<S>`: where the corner lands, and an \
                 `S` for the `@fragment` shader drawn with it, which takes that `S`."
            }
            Builtin::Fragment => {
                "On a line above a function: a fragment shader, run on the GPU for each pixel of \
                 what's drawn, giving its colour. It takes a `Fragment` (drawn over a rectangle) or \
                 what its `@vertex` shader gives, and may take a `&` to a struct of uniforms; its \
                 source for the GPU is `gpu::shader(name)`."
            }
            Builtin::Compute => {
                "On a line above a function: a compute kernel, run on the GPU once for each item \
                 of the buffer it fills, giving that item. It takes the item's index, a `usize`, \
                 and may take a `&` to a struct of uniforms; its source is `gpu::kernel(name)`."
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
                "In `@for t in @itself(T) { … }`: one copy of the body, for `T` itself, so `@annotation(t, Icon)` reads what the type is annotated with even if it has no fields to @for over. \
                 `@name(t)` is the type's name."
            }
            Builtin::Annotation => {
                "In `@for f in T { … }`: what field `f` is annotated with, `@Range(0..10)` above it, as `Range::of(0..10)`, or `none` if it isn't: \
                 `let r: Range? = @annotation(f, Range)`. In `@for t in @itself(T)`, what the type `T` is annotated with. Read by the program that wants the annotation: \
                 `Range` is its own type with an `of`, taking what's in the parentheses."
            }
            Builtin::Fields => {
                "In `@for T in @attribute(Eq) { impl Eq for T where T: @fields Eq { … } }`: \
                 a bound on `T`'s fields. It's a marked struct's or enum's implementation when \
                 every field's type has the trait (a raw pointer or a reference never does), \
                 unless the type has one of its own. The body goes through the fields with \
                 `@for f in T`."
            }
            Builtin::Attribute => {
                "`@for T in @attribute(Eq) { impl Eq for T { … } }`: the impls inside are \
                 for each struct or enum marked `@Eq`, wherever it's written. One whose `where` \
                 its fields can't meet is an error at the mark; inside `@if T: @fields Hash { … }` \
                 it's left out instead."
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
            Builtin::Requires => return None,
        })
    }
}

named_enum! {
    /// Which part of drawing a shader function is: `@vertex` or `@fragment`.
    pub enum Stage {
        Vertex = "@vertex",
        Fragment = "@fragment",
        Compute = "@compute",
    }
}

impl Stage {
    pub fn builtin(self) -> Builtin {
        match self {
            Stage::Vertex => Builtin::Vertex,
            Stage::Fragment => Builtin::Fragment,
            Stage::Compute => Builtin::Compute,
        }
    }
}
