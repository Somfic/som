# som

A compiled language without a garbage collector. Memory is checked by a borrow checker, and
array indexing and contracts are proven while compiling. Ordinary functions can run while
compiling, so there are no macros. Som compiles to C, for Linux, macOS, Windows and the web,
and its shaders to WGSL, for the GPU.

## A look at som

The snippets leave out `use som::io`, which `println` comes from.

### Errors are values

`u32!` is a `u32`, or a failure saying why there isn't one. A failure can't be ignored: it
has to be passed on with `?` or handled with `else`.

```som
fn parse_age(text: string) -> u32! {
    let age = u32::parse(text) else fail "`{text}` is not a number"
    if age > 150 { fail "{age} is too old" }
    age
}

/// `?` passes a failure on to the caller.
fn total_age(a: string, b: string) -> u32! = parse_age(a)? + parse_age(b)?

let age = parse_age("old") else 0          // a fallback: 0

let total = total_age("30", "200") else e => {
    println("error: {e}")                  // error: 200 is too old
    0
}
```

### Indexing is proven, not checked

`numbers[i]` compiles only where `i` is known to be in range. There's no bounds check left
to fail as the program runs.

```som
fn third(numbers: &[i32]) -> i32 {
    if numbers.len < 3 { return 0 }
    numbers[2]              // fine: the `if` above proves 2 < numbers.len
}

fn at(numbers: &[i32], i: usize) -> i32 = numbers[i]
```

```text
error: index `i` is possibly out of bounds
   6 │ fn at(numbers: &[i32], i: usize) -> i32 = numbers[i]
     │                                                   ━ nothing is known about `i` here
     ▪ use `numbers.get(i)`, which gives an optional
```

### Contracts

`@require` says what a function needs from its callers, and every call is proven to meet it.

```som
@require numbers.len > 0, "there's a last one"
fn last(numbers: &[i32]) -> i32 = numbers[numbers.len - 1]

let empty: [i32; 0] = []
let x = last(&empty)
```

```text
error: `(&empty).len > 0` is false here
   5 │ let x = last(&empty)
     │         ━━━━━━━━━━━━ `last` needs it: there's a last one
```

### Ownership without a garbage collector

Each value has one owner. Passing it moves it, and `&` lends it instead.

```som
fn total(numbers: List<i32>) -> i32 { … }

let numbers: List<i32> = [1, 2, 3]
let sum = total(numbers)
let again = total(numbers)
```

```text
error: `numbers` is used after it was consumed
   3 │ let sum = total(numbers)
     │                 ─────── consumed here, gone after this point
   4 │ let again = total(numbers)
     │                   ━━━━━━━ tried to use here, but it's gone
```

### Enums and match

A `match` has to cover every variant, and gives a value.

```som
enum Shape {
    Circle(f64),
    Rect { w: f64, h: f64 },
}

fn area(shape: Shape) -> f64 = match shape {
    Circle(r) => 3.14 * r * r,
    Rect { w, h } => w * h,
}

println(area(Shape::Rect { w: 2.0, h: 3.0 }))   // 6
```

### Code that runs while compiling

Any function can run while compiling. `@for` writes code out once per field, variant or
number, which covers what other languages use macros for.

```som
fn fib(n: i64) -> i64 = n if n <= 1 else fib(n - 1) + fib(n - 2)

@const FIB_30 = fib(30)   // worked out while compiling: the program only holds 832040

struct Point { x: i32, y: i32 }

/// Works for any struct.
fn describe<T>(value: &T) -> string {
    let mut text = ""
    @for f in T { text = text + "{@name(f)}: {value.f}\n" }
    text
}

print(describe(&Point { x: 1, y: 2 }))   // x: 1
                                          // y: 2
```

### Shaders in som

Shaders are written in som and compiled to WGSL while compiling. A closure can be a shader:
what it captures becomes its uniforms.

```som live
use sdl
use wgpu

let mut window = sdl::Window::open("waves", 800, 450)
let mut gpu = Gpu::open(&window)
while window.frame() {
    gpu.frame(&window)
    let time = window.time()
    // Runs on the GPU, once per pixel; `time` is sent along each frame.
    gpu.fullscreen((frag) => rgb(frag.uv.x, 0.5 + 0.5 * time.sin(), frag.uv.y))
    gpu.present()
}
```

A `@fragment` function is compiled for the GPU too, and is still an ordinary function that
can run and be tested on the CPU. `som build --emit wgsl` writes out the WGSL.

```som
struct Waves { pub time: f32 }

@fragment
fn stripes(frag: Fragment, u: &Waves) -> Vec4 {
    let k = 0.5 + 0.5 * ((frag.uv.x + frag.uv.y) * 10.0 + u.time).sin()
    vec4(k, k * 0.5, 1.0 - k, 1.0)
}
```

### C libraries, straight from their headers

`use extern "raylib"` reads `raylib.h`, and links the library. Nothing is written by hand.

```som
extern "raylib"

raylib::init_window(800, 450, "hello")
while !raylib::window_should_close() {
    raylib::begin_drawing()
    raylib::clear_background(Color::RAYWHITE)
    raylib::draw_text("Hello from som", 300, 200, 20, Color::DARKGRAY)
    raylib::end_drawing()
}
raylib::close_window()
```

## Getting started

With [Nix](https://nixos.org/), `nix run github:Somfic/som -- run hello` runs som, and
`nix profile install github:Somfic/som` installs it. Nix asks whether to use som's binary cache: say yes, or it
builds som itself, which takes a few minutes. If it says you aren't a trusted user, run
`cachix use som` first. Each [release](https://github.com/Somfic/som/releases) has it built for Linux,
macOS and Windows.

Build the compiler with `cargo build --release`. That gives `target/release/som`, which needs a C
compiler. It'll use `zig cc` if [Zig](https://ziglang.org/) is installed, or the system's `cc` (`$SOM_CC` overrides it).

```sh
som run hello          # a folder with a main.som; the current one if left out
som test hello         # runs its @test functions
som test hello -f add  # only the tests with "add" in their name
som build hello        # an executable, in hello/.build
som run --target web hello
som format hello       # lays its .som files out; `--check` only says which aren't
```

A large program (a thousand functions or more) is built as 32 C files, compiled at once, and what each
compiled to is kept in `.build/.objects`, so changing one function compiles one file. `SOM_C_UNITS=1`
builds any program as one file instead, and `SOM_C_UNITS=8` cuts it into 8; `--emit c` always writes the one.

`som lsp` is the language server, and `editors/vscode` has an extension that uses it.

## Learning som

- [A tour of som](docs/tour.md): the whole language, one feature at a time, from hello world
  to compile-time code
- [Errors](docs/errors.md): `T!`, `fail`, `?` and `else`
- [Compile-time code](docs/compile-time-code.md): `@const`, `@for`, `@if` and reflection
- [any](docs/any.md): values whose type is known only as the program runs
- [The web](docs/web.md): building for the browser
- [Shaders](docs/shaders.md): vertex and fragment shaders and compute kernels, written in som
- [example/](example): bigger programs, from tetris to a path tracer

## License

The compiler and its tools are under the [GNU General Public License](LICENSE), version 3 or later.
What you compile with som is yours, under any license you like: the code the compiler puts in a
program is excepted ([LICENSE-EXCEPTION.md](LICENSE-EXCEPTION.md)).

The standard library, `std/`, is under the [Apache License 2.0 with LLVM exceptions](std/LICENSE)
instead, so a program doesn't have to say it has some of it in it.
