named_enum! {
    /// The compiler's own `@` words. Any other `@name(…)` is a function called while
    /// compiling.
    pub enum Builtin {
        Unreachable = "@unreachable",
        Fail = "@fail",
        On = "@on",
        Test = "@test",
        For = "@for",
        If = "@if",
        Const = "@const",
        Where = "@where",
        After = "@after",
        Vertex = "@vertex",
        Fragment = "@fragment",
        Compute = "@compute",
        Name = "@name",
        Leaves = "@leaves",
        Fields = "@fields",
        PubFields = "@pub_fields",
        Ident = "@ident",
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
                "Stops with a message: `@fail(\"no room\")`. When the program runs, it says what \
                 failed and where, then stops it; in a `@const`, it's an error while compiling. \
                 Like `@unreachable`, it stands for a value of whatever type is expected there."
            }
            Builtin::On => {
                "On a line above a function: an event it's called on. `@on fail`: when the \
                 program fails, at `@fail` or `@unreachable`, with a `&Failure` saying what and \
                 where. The program's own listeners are called instead of the standard \
                 library's printer."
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
            Builtin::Fields => {
                "In an implementation for every type, `impl<T: @fields Eq> Eq for T`: a bound on \
                 `T`'s fields. It's a struct's or enum's implementation when every field's type \
                 has the trait (a raw pointer or a reference never does), unless the type has \
                 one of its own. The body goes through the fields with `@for f in T`."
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
            Builtin::After => {
                "On a line above a method: how a property of `self` changes when it's called, \
                 for what the compiler knows of it. `@after len + 1` on `push`: what was \
                 known of `len` before is known of `len - 1` after, so `list.push(x); \
                 list.at(0)` needs no check where `list.len` was known."
            }
            Builtin::Where => return None,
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
