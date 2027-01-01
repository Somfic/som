# Shaders

*Status (2026-11-23): vertex and fragment shaders, closures written as shaders, and
compute kernels compile to WGSL and run through WebGPU, with the `gpu` package (wgpu-native,
and SDL3 for the window): `example/wgpu`, `example/life`, `example/shooter`, `example/spheres`. WGSL is the
only shader language.*

A shader is ordinary som code that runs on the GPU: for each corner of a mesh (a vertex
shader), each pixel (a fragment shader) or each item of a buffer (a compute kernel). It's a
closure written where it's used, or an ordinary function. Which it is, the place that asks
for it says: `shader::vertex(f)`, `shader::fragment(f)` or `shader::compute(f)` give its WGSL, and
`gpu`'s `Shader`, `Material` and `gpu.fill` ask for it so. It's compiled for the GPU while
compiling, everything it calls with it, and it still runs (and can be tested) on the CPU.

## What's where

- **The language** (`crates/compiler/shader`, lowering, the compile-time pass): what
  `shader::vertex`, `shader::fragment` and `shader::compute` ask for, and `@if GPU`; compiling a function and what it calls to WGSL; `each_uniform`'s
  body for each struct or closure; `mem::size_of<T>()`. It knows nothing of a window or a GPU
  API: what it makes is WGSL text and a way to walk the uniforms.
- **`som::shader`** (`std/shader`): what shaders are written with and what a host needs, on both
  sides. `Fragment`, `Texture`, `Buffer<T>`, `Grid`, `Cells`; `shader::fragment(f)` and
  `shader::compute(f)`, a shader's WGSL (worked out while compiling); `shader::Compiled<U>`, the WGSL
  and a `U`'s uniforms, given to a host as `shader::Uniform`s.
- **`som::wgsl`** (`std/wgsl`): WGSL's built-in functions, `extern "wgsl"`, only on the GPU.
  Std's math and vectors are `@if GPU` on them.
- **`gpu`** (a package, not std): a host. The GPU (wgpu-native, imported from its header) and the
  frames of a window, which another package makes (`sdl`); `Gpu` and `Shader` load the WGSL and
  pack the uniforms; `Painter` draws flat shapes and text. It's a package of its
  own, named in a program's `@package.som` (see below), and opinionated: std has no native libraries to
  need. Any other host could be written against `som::shader` the same way.

## A closure: what it captures are its uniforms

```som
use sdl
use gpu

for mut frame in gpu::open<sdl::Window>("demo", 800, 450) {
    let time = frame.time()
    frame.fullscreen((frag) => rgb(frag.uv.x, 0.5 + 0.5 * time.sin(), 0.0))
}
```

The closure is the shader; `time`, which it captures, is a uniform, set from each frame's
closure. There's no struct of uniforms to write and nothing to set by hand. One that's a
struct of the program's own is set field by field (`camera.pos`). Captures have to copy,
since each is a value for the GPU. A closure captures the parts of a variable it reads when
the variable itself doesn't copy, so `g.camera` and `g.level.texture` inside it capture
those two, not all of `g`. A part that doesn't copy is still lent, and an error says what to
capture instead, except a `Buffer` or `Texture`, which is bound the same either way.

Each closure written out is its own shader (its own type), compiled once, and
loaded the first time it's drawn. One can be kept from frame to frame: `let mut background = gpu::Shader::empty()`
before the loop, and `background.fullscreen(frame.gpu(), (frag) => …)` in it.
`(frag) =>` needs no type: `empty()` is in an impl bounded by
`U is fn(Fragment) -> P`, `P` a `shader::Pixel`. `shader.draw(&mut gpu, x, y, width, height, closure)` draws it over
part of the window instead (in pixels; `gpu.scale` is pixels to a point).

## A fragment shader function and a struct of uniforms

```som
struct Stripes { pub time: f32, pub tint: Color, pub image: shader::Texture }

fn stripes(frag: Fragment, u: &Stripes) -> Color {
    let k = 0.6 + 0.4 * ((frag.uv.x + frag.uv.y) * 10.0 + u.time).sin()
    u.image.sample(frag.uv).rgb * u.tint * k
}

let mut striped: gpu::Shader<Stripes> = gpu::Shader::fragment(stripes)
striped.fullscreen(&mut gpu, Stripes { time, tint, image })
```

A shader asked for is compiled for the GPU while checking, so `som check` reports a broken
one. A fragment shader takes a `Fragment` (`uv`, from (0, 0) at the top left to (1, 1)
at the bottom right of what's drawn; `color`; `position`, in pixels), a `&` to a struct of
uniforms, or both, and gives the pixel's colour, which is blended over what's there by its
alpha.

## `shader::Compiled<U>` and the uniforms

A `shader::Compiled<U>` is a shader's WGSL (`wgsl`, made while compiling: `shader::fragment(f)` costs
nothing when it runs) and the type of its uniforms, `U`: a struct, or the closure.
`shader.each(&u, (i, name, value) => …)` calls back with each uniform's index, its name and
its value as a `shader::Uniform` (`Float`, `Int`, `Uint`, `Bool`, `Vec2`–`Vec4`, `Texture`,
`Buffer`, or `Numbers` for an array or an integer vector). It's `shader::each_uniform`, whose
body the compiler writes for each `U` (`crates/compiler/6-lower/src/uniforms.rs`): a
struct's fields, going into the program's own structs among them, or a closure's captures;
each value made with `Uniform::from(&field)`. No list, no loop.

A uniform is an `f32`, `i32`, `u32`, `bool`, a vector of 2 to 4 numbers, an array of numbers
or `f32` vectors, an array of structs, a `Texture`, a `Buffer`, or a struct of the program's own
holding those. The fields have to be `pub` for now: `each` reads them from the standard
library.

An array of structs, `spheres: [Sphere; 4]`, is WGSL's own `array<Sphere, 4>`: its items'
fields are numbers, vectors and matrices of them, or such structs (no `bool`, which a uniform
buffer can't hold). Each struct is declared aligned to 16 bytes, with an `@size` on its last
member making it a multiple of 16 long, as a uniform buffer needs; the host gives each item's
fields in order, `Uniform::Pad` before each item and after the last aligning it to 16. So
`for sphere in s.spheres { … sphere.radius … }` reads it as it's written, no packing into
`Vec4`s.

In WGSL every uniform but a texture or buffer is a member of one struct, `SomUniforms` (group
0, binding 0), in the order `each` gives them. The host packs them by WGSL's rules: each at
the next multiple of its alignment (4 for a number, 8 for a `vec2`, 16 for a `vec3`/`vec4`).
An array's items are 16 bytes apart, so `[f32; N]` and `[Vec2; N]` are declared as arrays of
`vec4`s, and the shader copies out the first of each. A `bool` is a `u32`. The sampler is
binding 1, and each texture and buffer the next, in order. The module has its own vertex
shader, `vs_main`, one triangle over the viewport, and `fs_main`, which calls the shader;
the host sets the viewport to where it's drawn.

The shader reads its uniforms where they are: its `&U` isn't passed, and `u.lights[i]` is
`som_u.lights[i].xyz`. A function given a `&` into the uniforms (`halls(frag, &s)`,
`ripple(&u.image, …)`) gets a copy of its own reading them in place too, `f_halls_u`: WGSL
can't pass a pointer to the uniform buffer, and copying it into each call would put every
array among them in the function's own memory for each pixel.

## Meshes: a vertex shader and what it passes on

A vertex shader runs for each corner of a mesh. It takes a struct of the corner's numbers
and may take a `&` to a struct of uniforms; it gives a `shader::Vertex<S>`: where the corner
lands, in clip space, and `passed`, an `S` of the program's own. The fragment shader drawn
with it takes that `S`, each field blended between the triangle's corners for the pixel:

```som
struct Corner { pub pos: Vec3, pub normal: Vec3 }
struct Surface { pub world: Vec3, pub normal: Vec3 }

fn place(c: Corner, s: &Scene) -> shader::Vertex<Surface> {
    let world = s.model * vec4(c.pos, 1.0)
    shader::Vertex { position: s.view_projection * world, passed: Surface { world: world.xyz, normal: … } }
}

fn shade(surface: Surface, s: &Scene) -> Color<Linear> { … }

let ball: gpu::Mesh<Corner> = gpu.mesh(corners.as_slice(), indices.as_slice())
let mut material = gpu::Material::new(place, shade)
material.draw(&mut gpu, gpu::SCREEN, &ball, Scene { … })
```

`Material::new` is bounded so that the `S` the vertex shader gives is the one the fragment
shader takes: a mismatch is a type error. Both take the same uniforms.

- **The corner** is a struct of numbers and vectors of them (`f32`, `i32`, `u32`, `Vec2`…
  `Vec4`): each field is a vertex attribute, `@location(i)` in field order, read from the
  mesh's buffer as the CPU lays the struct out. The host finds each field's format by going
  through the struct with `@for f in T` and a trait, `gpu::Attribute`.
- **What's passed on** is the same: numbers and vectors. Each field is `@location(i)` of
  `SomVaryings`, declared alike in both modules, since both are made from `S`. Integers are
  taken from the first corner (`@interpolate(flat)`) rather than blended.
- **The two modules** are compiled apart, `shader::vertex(place)` and `shader::fragment(shade)`: a
  vertex module with `vs_main`, and a fragment module with `fs_main` taking `SomVaryings`. A
  fragment shader taking a `Fragment` instead keeps its own vertex shader, over a rectangle.
- **Depth**: `gpu` keeps a depth buffer the size of the window, cleared by the first
  `Material` drawn each frame, so nearer pixels hide those behind.

### Both written as closures: `shader::Shaders`

A vertex shader and a fragment shader can both be closures, written where they're drawn, as
a `shader::Shaders { vertex, fragment }`. What each captures are the uniforms of both: each is
compiled, `shader::vertex(&shaders)` and `shader::fragment(&shaders)`, declaring one `SomUniforms`
of the vertex shader's captures and then the fragment shader's, and `each_uniform(&shaders, …)`
gives them in that order, so the two modules read one buffer:

```som
let mut lit = gpu::Material::closures()
for mut frame in window {
    let camera = view_projection(time)
    let tint = vec3(1.0, 0.6, 0.3)
    lit.draw(frame.gpu(), gpu::SCREEN, &ball, shader::Shaders {
        vertex: (c: Corner) => shader::Vertex { position: camera * vec4(c.pos, 1.0), passed: c.normal }
        fragment: (normal: Vec3) => {
            let lit = normal.dot(sun).max(0.0)
            rgb(tint.x * lit, tint.y * lit, tint.z * lit)
        }
    })
}
```

`Material::closures()` takes nothing, as `Shader::empty()` doesn't: the material's type, which
names the closures' types, comes from where it's drawn, and the pair is compiled the first time
it is. Its impl is bounded so that what the vertex shader passes on is what the fragment shader
takes. Each pair written out is its own; drawn again, it's given this draw's captures.

### Where a material draws

A material has a kind, its third type argument: for one made by `Material::new`, `plain` or
`closures`, what its fragment shader gives, a colour (`Color`, `Color<Translucent>`,
`Color<Linear>`…) or a struct `T` of numbers for each pixel; for `depth`, depths alone
(`gpu::DepthOnly`). One `draw`, and
`draw_instanced` for many of the same mesh, takes where it goes, a `gpu::Destination` of
that kind:

| kind | destinations |
|---|---|
| a screen colour, `Color<A>` | `gpu::SCREEN`; a `gpu::Clip` of it (a rectangle and a range of indices, a user interface's); a `gpu::Layer` of a texture array; a `gpu::Face` of a cube |
| light, `Color<A, Linear>` | a `gpu::Layer` or a `gpu::Face`, to be tone mapped before it's shown: not the screen |
| any `T` a texture reads | a `&mut shader::Texture<T, S>` of the same `T` (`gpu.blank`), kept as numbers; an opaque colour to one of the translucent colour too, its alpha then 1 where it's drawn |
| a struct `T` | a `&mut shader::Image<T>`, the same `T`, each field drawn to a texture of its own and packed into the image's items |
| `DepthOnly` | a `gpu::DepthLayer` of a depth map; `gpu::ImageDepths` of an image, a prepass |

So a material drawn where it can't draw, light to the screen, or to an image of other items,
is a type error. A field holding a material names its kind by the fragment shader's,
`gpu::Material<Corner, Forward, shade::return>`. How
it draws is given where it's made, by value, so there's no later time to change it:
`.blend(gpu::Blend::Added)` or `Blend::Over` (premultiplied) for one of a colour,
`.depth_test(gpu::DepthTest::Off)` or `DepthTest::Equal` (after a prepass), and for depths
`.bias(constant, slope)`; a prepass into an image's `ImageDepths` takes its layout from the image:

```som
let mut sprites = gpu::Material::new(place_sprite, shade_sprite).blend(gpu::Blend::Added).depth_test(gpu::DepthTest::Off)
sprites.draw_instanced(&mut gpu, &mut target, &square, uniforms, count)
```

A texture to draw to is made by `gpu.blank(width, height)`, or `gpu.blank_multisampled`
for 4 samples a pixel, resolved when it's read; it has a depth of its own, and the first
draw to it each frame clears it (`gpu.clear(&texture)` for the next). A shader reads it as any
texture, `sample(uv)`, or `get(p)` for a pixel as it is:

```som
let mut light: shader::Texture<Color<Translucent, Linear>> = gpu.blank_multisampled(width, height)
lit.draw(&mut gpu, &mut light, &mesh, uniforms)
gpu.fill(&mut picture, (p) => light.get(p))
```

### Draws the GPU counts

`draw_counted` draws a mesh as many times as the first item of a `shader::Atomic<u32>` says when
the GPU gets to the draw: a number a kernel worked out, never read back. The particles do: the
step kernel adds each particle alive after it to a list, `alive.set(alive_count.add(0, 1), i)`,
and the sprites are drawn `alive_count` times, each reading which particle it is from the list
by `shader::instance()`, so a dead slot costs nothing:

```som
sprites.draw_counted(&mut gpu, &mut target, &square, Sprites { alive: pool.alive.plain(), … }, &pool.alive_count)
```

`gpu` keeps a slot of five numbers for each such draw, as WebGPU's indirect draws read them:
its range of indices is written with the uniforms, and the GPU copies the count in, before the
draw's pass.

### Many meshes in one draw

Meshes of one corner struct are all in one buffer on the GPU, and the indices of every mesh in another, so a list of
them is drawn by one call. `push` gives the number of the mesh's first instance, by which the vertex shader finds what's
of its own, in a buffer with an item for each:

```som
let mut draws: gpu::Draws<Corner> = gpu.draws()
for thing in &things {
    let _at = draws.push(&thing.mesh, 1)
    placed.push(thing.place)
}
let places = gpu.upload(placed.as_slice())
gpu.choose(&mut draws, (i) => if seen(camera, places.clamped(i)) { 1 } else { 0 })   // if some are out of sight
lit.draw_all(&mut gpu, gpu::SCREEN, &mut draws, Scene { camera, places })
```

Drawing 10000 meshes so takes the CPU 0.3 ms, and one by one 5 ms. `choose` runs a kernel that says how often each is
drawn, so what's out of sight is left out by the GPU itself. With textures found in the list of them by what's in a buffer,
the meshes can each have a material of their own.

- A list has where its meshes are and doesn't keep them: a mesh dropped while a list has it is drawn as whatever is there next.
- A `moving_mesh` has a buffer of its own, and is drawn on its own.
- A browser has no call for many draws at once, so they're recorded one by one there, still as the GPU chose them. Where
  `gpu.chooses_draws` is false, `choose` does nothing and all are drawn.

What still fails when it's drawn: the same material to two kinds of texture (a `blank` one
and a `Layer`, or ones of different formats or samples), and a texture drawn to and read by
the same draw.

`example/spheres` lights a grid of spheres by Cook-Torrance (GGX, Smith, Schlick), from
smooth to rough, metal and not, all in som.

## Compute kernels

A kernel is a closure given an index, `(i) => …`, run on the GPU once for each item of the
buffer it fills, giving that item. What it captures are its uniforms, as a shader's are, and
a `shader::Buffer<T>` among them is read with `get`:

```som
let input = gpu.upload(&numbers)                 // a shader::Buffer<f32>
let mut output: shader::Buffer<f32> = gpu.buffer(1000)
gpu.fill(&mut output, (i) => input.get(i) * 2.0 + 1.0)
gpu.read(&output, &mut back)
```

The `Gpu` loads each kernel the first time it runs and keeps it, found again by its source,
and so for `gpu.update`, `gpu.each` and `gpu.fullscreen` for a fragment shader: there's
nothing to hold. A closure made afresh each frame, its captures this frame's values, is the
same kernel each time.
Two buffers a kernel goes back and forth between, reading one and filling the other, are
swapped with `mem::swap(&mut now, &mut next)`.

`gpu.read` waits for the GPU to finish everything it's been given. What's read every frame
is read without waiting instead: `gpu.read_later(&buffer)` starts a `shader::Reading`, after the
work given so far, and `gpu.take(reading, &mut into)` copies it out once the GPU's done.
Taking gives the reading up: it's given back while the GPU isn't done, and `none` once it's
copied out, so a reading can't be taken twice. What's taken is a frame or so old, and later
work doesn't change it.

```som
reading = gpu.take(reading, &mut back) else {
    // `back` as the buffer was when the reading started.
    gpu.read_later(&particles)
}
```

A kernel can `update` a buffer instead, given the item as it is too, `(i, item) => …`, and
changing it in place: `example/pathtracer` adds each frame's light to its sums this
way. Each invocation only sees its own item, so they can all run at once. One that reads
other items of the buffer, like `example/life`'s step reading a cell's neighbours, fills
another buffer instead.

For pixels or a board's cells there's `shader::Image<T>`, `gpu.image(W, H)`: `width` × `height`
items, row after row. `fill` and `update` of an image give the kernel each item's position, a
`Vec2i` column and row, instead of its index (`(p) => …`, `(p, item) => …`), and an image a
kernel or shader captures is read with `get(p)` or `get(x, y)`, or at a fragment's `uv` with
`sample(frag.uv)`, the nearest item, as a `Texture` is sampled. `image.pixel(uv)` is the pixel a
`uv` is in, and `image.uv(p)` where a pixel's middle is. Its `width` and `height` are readable in
a kernel or shader too (`image.width as f32`), to find a place in it, as a kernel that looks up
where a surface was a frame before does:

```som
let mut now: shader::Image<i32> = gpu.image(W, H)
step.fill(&mut gpu, &mut next, (p) => {
    let left = now.get((p.x + W as i32 - 1) % W as i32, p.y)
    …
})
```

Which `fill` is meant is chosen by the buffer's type: a closure whose parameters aren't
written is checked once one is chosen, as that one wants. In WGSL the position is
`vec2<i32>(i32(i % som_u.som_width), i32(i / som_u.som_width))`, the width the host gives
after the uniforms; a captured image is a storage buffer and its own `…_width` uniform, and
`get(x, y)` reads item `y * width + x`. `sample(uv)` works out the image's height from its
buffer's length, `arrayLength`, and clamps to the edges; so does `height`, and `width` is the
uniform.

### Atomics: many runs changing the same place

A `shader::Atomic<T>`, `gpu.atomics(len)`, is `len` `u32`s, `i32`s or `f32`s that many runs of a kernel
change at once, each change whole, so none is lost to another made at the same moment, as it
would be in a `Buffer`: `add`, `sub`, `min`, `max`, `and_bits`, `or_bits`, `xor_bits` and
`exchange`, each giving the item as it was, and `get` and `set`. A kernel that only does this
gives nothing, and is run a number of times with `each`:

```som
let counts: shader::Atomic<u32> = gpu.atomics(256)
gpu.each(pixels.len, (i) => { counts.add(brightness(pixels.get(i)), 1) })
gpu.read(&counts.plain(), &mut histogram)
gpu.clear(&mut counts)
```

`gpu.clear` takes a `Buffer`, an `Atomic`, or a struct of them (`gpu::Clear`, by `@fields`),
and `gpu.room(len)` makes any of those, each part `len` long (`gpu::Room`): so a struct of
named atomics is made and cleared in one go, `let mut cells: Cells = gpu.room(MAX_CELLS)`,
`gpu.clear(&mut cells)`.

In WGSL it's a `var<storage, read_write>` of `array<atomic<T>>`, and its methods WGSL's
`atomicAdd(&a[i], v)` and the rest. A kernel or a fragment shader can capture one; a vertex
shader can't, as WebGPU doesn't let it write. `plain()` is the same memory as a `Buffer<T>`,
for the host to read back and a shader to read as any buffer. A kernel run with `each` is told
how many times it runs by the last uniform, `som_count`, as it fills no buffer.

WGSL's atomics are whole numbers, so an `Atomic<f32>` holds its items' bits, `atomic<u32>`:
`get`, `set` and `exchange` are a `bitcast` either side, and `add`, `sub`, `min` and `max` a
loop of `atomicCompareExchangeWeak` in a function of their own, trying again while another
thread changed the item first. That's slower than a whole number's add where many change the
same item, about twice in `example/nbody`'s busiest cells, but saves working in fixed point.
The `_bits` methods are only for whole numbers.

A struct of the program's own holding only `Atomic`s, buffers, images and textures is lent as
they are, each field bound by itself, so related atomics can be named rather than packed into
one:

```som
struct Cells {
    pub light: shader::Atomic<f32>,
    pub shadow: shader::Atomic<f32>,
}

fn splat(cells: &Cells, i: usize, light: f32) {
    cells.light.add(i, light)
}

gpu.each(BODIES, (i) => splat(&cells, place(i), 0.5))
```

### Groups: shared memory and barriers

A kernel's threads run in groups of `shader::GROUP`, 64. `shader::lane()` is a thread's place in its
group and `shader::group()` the group's. Memory a group shares, `shader::Shared<T, N>`, is made in
the kernel with `shader::shared()`, and read and set with `get` and `set`; `shader::barrier()` waits
for every thread of the group to get there, and for what each set before it to be there for
all. So a group can fetch a tile of a buffer together, a thread an item, and then each read
all of it, rather than every thread reading every item from the buffer:

```som
step.fill(&mut gpu, &mut next, (i) => {
    let tile: shader::Shared<Vec2, 64> = shader::shared()
    let mut pull = vec2(0.0, 0.0)
    for t in 0..(BODIES / shader::GROUP) {
        tile.set(shader::lane(), bodies.get(t * shader::GROUP + shader::lane()).pos)
        shader::barrier()
        for j in 0..shader::GROUP { pull = pull + pulled_by(me, tile.get(j)) }
        shader::barrier()
    }
    …
})
```

Each `shader::shared()` is a `var<workgroup>` array of its own; a function given a `&` to one is
bound to it, as to a captured buffer. A kernel that waits at a barrier runs for every thread
of each group, the last group's past the end too, so all reach it; only the items there are
are stored. (One run with `each` gets indexes up to the group's end: check them.)

WGSL needs every thread of a group to reach a barrier, the same number of times, and naga
doesn't check it. som does, while compiling (`crates/compiler/shader/src/uniformity.rs`): what
can differ between a group's threads varies (the item's index, `lane()`, what an `Atomic` or
`Shared` memory gives, a buffer's item at an index that varies, and what's worked out from
those or set where only some threads go), and a barrier, or a call to a function that waits at
one, where a branch whose condition varies decides whether it runs (before the paths join;
an early `return` too) is an error, at the barrier.

`shader::tiled(&items, start, (acc, j, item) => …)` does that dance for any buffer: it goes
through every item in order, each tile fetched by the group together, folding what `step`
works out from `start`, and it handles a last tile that isn't full. Given a `pick` too,
`shader::tiled(&items, pick, start, step)`, the tile holds only what `pick` makes of each item, so
less is fetched and kept; `example/nbody` shares only each body's position and mass this way,
and it's faster than its hand-written tiles were (2.6 ms against 2.9 for 8192 bodies). Every
thread of the group has to call it, as it waits at barriers.

```som
let mass = (b: Body) => Mass { at: b.pos, mass: b.mass }
let pull = shader::tiled(&bodies, mass, vec2(0.0), (pull: Vec2, j: usize, other: Mass) => pull + pulled_by(me, other))
```

A kernel is timed by running it through a `gpu::Span`, kept from frame to frame:
`span.fill(&mut gpu, &mut output, (i) => …)` (or `update`, or `each`) runs it in a pass of
its own, and `span.ms(&mut gpu)` is how long it last took on the GPU, in milliseconds, from
the GPU's own timestamps: the latest it's said, without waiting for it, so a frame or so
behind and cheap to show every frame. 0 where the GPU can't time its work, or before it's
said. A stretch of passes is timed with `span.begin(&mut gpu)` before them and
`span.end(&mut gpu)` after, where the GPU can write timestamps between passes. A pass of a
pipeline keeps a span for each kernel it times (`self.trace.fill(gpu, &mut image, (p) =>
shade(p, bounces))`).

A `Buffer`, `Image` or `Atomic` is a handle, which copies as a number does: each copy names
the same items on the GPU, so a struct of a draw's uniforms or a kernel's captures holds one
by value. What writes it takes it as `&mut`. A kernel that reads the buffer it fills, which
the GPU refuses (a buffer is either read or written in one dispatch), is stopped when it's
run, with "a kernel can't read the buffer it fills": through a copy, the borrow checker
can't see it, as it can't for a texture drawn to and read in one draw.

`shader::compute(f)` is its WGSL: `cs_main`, 64 threads to a group, storing what the closure gives
at `i` for each `i` below the buffer's length (or a function, taking the
index, the item if it updates, and a `&` to a struct of uniforms). A shader can capture a buffer too: `example/life`
steps the Game of Life with kernels and draws it with a shader, all reading buffers that
never leave the GPU.

A buffer's items are laid out as the CPU has them, so the host copies an array of them in and
out as it is. In WGSL a buffer is an `array<u32>`, and each item is read and written word by
word by a function made for it (`som_load_buf_cells`, `som_store_Particle`), converting with
`bitcast`. An item is made of 4-byte numbers, `f32`, `i32` and `u32`, and `bool`s, in vectors,
arrays, structs, enums and optionals, each read from where C puts it (the compiler's one
layout, `som_mir::layout`, which compile-time code shares): a `bool` is a byte of a word,
read with `extractBits` and written with `insertBits`; an enum is its `u32` tag and common
fields, then its variants' own fields sharing one place, of which a store writes only the
tag's; an optional is its `bool`, then its value. An item's size is a multiple of 4 bytes, so
no two share a word, which a thread writing a `bool` would race. (Not `usize`, 8 bytes on the
CPU and 4 on the GPU, nor `f64`.)

WGSL can't pass a pointer to a buffer to a function yet (naga doesn't take
`unrestricted_pointer_parameters`). A function can still take a `&` to a buffer, image or
`Atomic` the kernel or shader captures, `neighbours(&cells, i)`: it isn't passed, but bound,
as a `&` into the uniforms is, and the function has a copy of its own for each that reads it
where it's declared.

`mem::size_of<T>()`, which the host needs to make a buffer, is the size the compile-time pass
lays `T` out at: as C does.

## The `gpu` package

It's in a [repository of its own](https://github.com/som-language/wgpu), and a program names it in its
`@package.som`, `uses: [git("github.com/som-language/wgpu", "main")]`, and then
`use gpu` anywhere in the program. A package is a folder of `.som` files, as a program's own
module is.

The window is another package's, [`sdl`](https://github.com/som-language/sdl) (`brew install sdl3`):
`gpu::open<sdl::Window>(title, width, height)` opens it and the GPU that draws to it (`brew install
wgpu-native`; for hardware ray queries `brew install somfic/tap/wgpu-native-ray-tracing` in place of
`wgpu-native`, the fork the flake builds too). Neither package needs the other: what `gpu` opens is any
`window::System` that is a `window::Surface`, traits in `som::window` that say how a window is opened and gives
its input, what the system calls it and how big it is. `gpu::Gpu::headless()` is a GPU with no window at all.

A loop goes through the window's frames, until it's closed or Escape is pressed: `for mut frame in window`.
Each is shown when it goes out of scope. Only a frame can be drawn on, and the loop takes the window, so there's no
drawing outside a frame and none to forget to show. `frame.gpu()` is the GPU, for a `Material`, a kernel or a texture,
and `window.gpu()` is it before the first frame, to load on. Either lends the frame or the window, so what's
asked of the frame (`frame.time()`) is asked first. Also:

- On a frame: `frame.fullscreen(shader)`, `frame.fitted(width, height, shader)`, `frame.rect`, `frame.circle`,
  `frame.text`, `frame.text_width`, `frame.size()` and `frame.screenshot(path)`; positions are in points.
- Input: `frame.pressed(R)` (since the frame before), `frame.held(W)`, `frame.mouse()` (as a `uv`),
  `frame.mouse_moved()` (after `frame.system().grab_mouse()`), `frame.wheel()`, `left_held`, `right_held`.
  `frame.system()` is the window as its package has it, for what only that one can do.
- Time: `frame.time()`, `frame.delta()`, `frame.fps()`.
- Data: `gpu.load_texture(w, h, pixels)`, `gpu.load_grid(&mut grid)`, `gpu.buffer<T>(len)`,
  `gpu.upload(&items)`, `gpu.write(&buffer, &items)`, `gpu.read(&buffer, &mut into)`,
  `gpu.read_later(&buffer)` and `gpu.take(reading, &mut into)`.
- `gpu::Painter::new(&mut gpu)`: `rect`, `circle`, `text` (a 5 by 7 font of its own, space to
  `~`) and `text_width`, in points. Its shader is a function in `gpu` like any other.

## `@variant`: only the code a draw needs

A GPU gives a shader what its largest way through needs, so code behind an `if` that isn't taken can
still slow it down. `@variant` before an `if` or a `match` has a version compiled for each way it goes:

```som
@Copy
struct Ground { sea: bool, kind: u32, time: f32 }

fn shade(frag: shader::Fragment, ground: &Ground) -> Color {
    @variant if ground.sea { return waves(frag, ground.time) }
    @variant match ground.kind {
        0 => rock(frag)
        1 => sand(frag)
        _ => grass(frag)
    }
}
```

The version is picked for each draw or run of a kernel, on the CPU, by what the uniforms hold. So the
condition goes by uniforms alone, whole numbers or `bool`s, with `!`, `&&` and `||`. What differs from
pixel to pixel is an error. On the CPU it's a plain `if`.

- **Only versions that are used are made.** The first one is made where the shader is loaded. Another
  is made on another core while the program goes on, and until it's there a general one, with all of the
  code, is drawn with: the picture is the same, only slower to draw. That one is made some 30 frames
  after the shader is loaded. A frame waits only if it needs a new version before then.
- **`build` makes them ahead**, on a loading screen say, and waits for them. `Material` and `Shader` have it:
  `material.build(&mut gpu, &[land, sea])`, with uniforms as they'll be drawn with.
- **At most 64 of one shader are made.** The rest are drawn with the general one, and the program says so.

It's worth it before an `if` with a lot behind it (loops, texture lookups) that goes the same way for a
whole draw. Before a small one it gains nothing, and one on a number that changes each frame makes
versions all the time. `som run --profile` counts how often each `if` on a `bool` uniform goes each way,
and says where one may help:

```
▪ try `@variant` on the `if` at main.som:15  if asked.rough { x += bumps(x) }
  `asked.rough` is a uniform, and what's behind it in `of`, a loop, never ran: a version without it may be faster
```

## Seeing the WGSL

`som build --emit wgsl` writes every shader asked for as the GPU gets it, a file each next to
the output (`main.stripes.wgsl`); `--emit wgsl=DIR` puts them in DIR, and `--emit wgsl=-`
prints them. Shaders are compiled for the GPU while checking, so `som check` and the editor
report a broken one. One nothing asks for isn't a shader, only a function, and is said to be
never used like any other.

Each shader's WGSL is then read and checked by naga, wgpu's own shader compiler
(`crates/compiler/shader/src/validate.rs`), so WGSL that wgpu would refuse when the program
runs is an error while compiling instead. That's a bug in the translator, and the error says
so, with naga's words and the line of WGSL.

`tests/tests/wgsl.rs` also fails a shader in `tests/corpus/shaders` that falls back to a jump
table. `SOM_WGSL_EXTRA=$PWD/example/shooter` checks one more program's (an absolute path).

## Swapping shaders while the program runs

`som run --hot <program>` runs it, and each time a file of it is saved, checks it again and
swaps in each shader whose source changed, without starting the program again:

```
watching: 100 files; a saved shader is swapped in as the program runs
compiled: shade, shade_ray_queries
swapped in main.shade
```

`compiled` is `som run`'s, once it has written a shader's new source; `swapped in` is the
program's, once a draw has loaded it. A shader's body, what it calls and a constant only it
uses are swapped. One whose uniforms, inputs or outputs changed needs the CPU to give it
something else, so it's said and left as it was, as is a shader added or one no longer asked
for; code the CPU runs isn't swapped at all. A save with an error shows the error, and the
program goes on as it was.

How: the program is built with each function that gives a shader's source (`shader::fragment(f)`
and the rest) noting it under a name that doesn't move with the lines, `main.shade` (its file's
and its function's, or `main.closure`, `main.closure_2` for closures, in the order they're
written). `som run` writes each new source into `.build/hot/<name>.wgsl` beside the program,
then the count of swaps into `generation`. A host asks `shader::current(source)` each time it
draws, with the source it has: the newest swapped in for that shader, at the same place until
the next is, so a host that keeps its pipelines by where their source is makes a new one then.
Outside `--hot` it's `source` itself. `gpu`'s `Material`, `Shader` and kernels ask; the
runtime is `crates/compiler/10-codegen/src/hot.c`, and the watching `crates/tools/cli/src/hot.rs`.

## Vectors

`Vec2`, `Vec3` and `Vec4` are `Vector<N, f32>`, made with `vec2(x, y)`, `vec3(xy, z)`,
`vec4(rgb, a)` and so on. They have `+ - * /` (with another vector or an `f32`, on either side
of `*`), `-v`, `.x .y .z .w` and every swizzle of them, and `dot`, `length`,
`normalized`, `mix`, `clamp`, `abs`, `min`, `max`, `floor`, `round`; `f32` has `sin`, `cos`,
`pow`, `sqrt`, `fract`, `clamp`, `mix`, `smoothstep` and more as methods. In a shader each is
WGSL's own; on the CPU, ordinary code.

- **Swizzles**: any two to four components in any order, repeated or not, are a new vector:
  `v.zyx`, `p.xxyy`. They're the standard library's own props, written out once in the generic
  `impl Vector` by nested `@for`s, `@ident(p0, p1, p2)` making each name and `@if
  i0 < N && …` keeping each to the vectors that have its components (`std/data/vector.som`), so
  an editor lists them; on the GPU each is WGSL's own `.zyx`. Reading only, for now.
- **Colours** are `Color<A: Alpha = Opaque, S: ColorSpace = Screen>`, a distinct type made
  like `Vector<@channels(A), f32>`: whether it has an alpha, and so how many numbers it is, is
  part of its type. A plain `Color` is red, green and blue; a `Color<Translucent>` how opaque it
  is too. `a` is only a translucent colour's, so lighting worked out in a `Color` never touches
  an alpha by mistake; `c.with_alpha(0.5)` gives one, `glass.rgb` leaves it out. Their swizzles
  go by `rgb` (and `a`): two letters a `Vec2`, three a `Color`, four a `Color<Translucent>`.
  `rgb(…)` makes a `Color`, `rgba(…)` a `Color<Translucent>`, and `hsv(…)` and `oklch(…)` one
  from a hue. A plain vector has no `rgb`: that's a colour's.
- **Screen colours and light**: which space a colour's amounts are in is part of its type too,
  `S`. A plain `Color` is what the screen shows: what `rgb` and hex codes make, and what a
  shader gives. A `Color<Linear>`, made by `linear(r, g, b)`, is light in physical amounts, which
  adds and scales as light does: what lighting is worked out in. The two don't mix, and
  `c.to_linear()` and `light.to_screen()` go between them (each channel to the power of 2.2,
  or 1 / 2.2).
- **Tone mapping**: `light.gt7()` (Gran Turismo 7's), `light.agx()`, `light.aces()` and `light.reinhard()` ease light of
  any brightness into 0 to 1, before it's shown: `light.gt7().to_screen().with_alpha(1.0)`.
- **Textures from data**: `gpu.texture(width, height, &colours)` of a slice of
  `Color<Translucent>`s, or `gpu.texture(64, 64, (x, y) => …)` giving each pixel's colour; each
  channel kept as a byte.
- **Where a pixel is**: `frag.size` is how many pixels across and down what's drawn is (worked
  out from how `uv` changes between pixels, `dpdx`), `frag.pixel` the pixel's place in pixels
  from the top left, `frag.from_middle` from the middle, and `frag.centered` from -1 to 1 up
  the height with the width kept square: a ray through it is `vec3(frag.centered, -1.0)`, and
  no `aspect` uniform is needed.
- **A fragment shader gives** a colour (`shader::Pixel`), in the space of what it's drawn to: a
  screen colour (`Color`) for the window and pictures shown as they are, light
  (`Color<Linear>`) for a 16-bit float target a renderer adds light up in. An opaque one is
  drawn with an alpha of 1; a `Color<Translucent>` or `Color<Linear, Translucent>` is blended
  by its alpha. A `Vec4` isn't one: it says nothing of which space it's in. (The shader
  compiler itself takes any vector of three or four floats as a colour, as `distinct` types
  are gone by then; `gpu`'s `Pixel` bound is what keeps to colours.) `frag.color`, the colour of what's drawn, is a `Color<Translucent>`. The painter's colours (`rect`, `text`, …) are
  `Color<Translucent>`s.
- **Made of parts**: `vec4(rgb, 1.0)`, `vec4(xy, zw)`, `vec4(xy, z, w)`, `vec4(x, yzw)`,
  `vec3(x, yz)`, `vec3(v)` for three of one number.
- **With a number, each component**: `light.min(1.0)`, `v.max(0.0)`, and `clamp` between two
  vectors as well as two numbers; on the GPU, the number spread to the vector's type.
- **`as` between vectors**: `p.floor() as Vec2i`, `cell as Vec2`. `as` that isn't between
  numbers, pointers or C's text is the target's `From`: the standard library's convert a
  vector's components as numbers convert, and any type can have its own.

## Areas: a width × height of anything kept row after row

`shader::Area { width, height }` is the shape of items kept row after row in something one long,
a `Buffer`, an `Atomic`, or a struct of them all read at the same index:
`area.index(x, y)` (or `index(at: Vec2i)`) is the index of a column and row, `none` off the
edge; `area.around(p)` the four items round a point, where item `(x, y)`'s middle is at
`(x, y)`, each a `Corner` with its `index` (`none` off the edge) and its `weight` in blending
them. So a bilinear read is a loop:

```som
let mut sum = vec3(0.0)
for corner in grid.area.around(at) {
    let i = corner.index else continue
    sum = sum + vec3(cells.light.get(i), cells.tinted.get(i), cells.shadow.get(i)) * corner.weight
}
```

It's plain data, so a shader captures it as a uniform: the standard library's structs whose
fields are all `pub` (not the ones the language knows itself, like `Texture`) are gone into as
the program's own are.

## Matrices

`Matrix<C, R>` (`som::data`) is `C` columns of `R` rows of `f32`s, as WGSL's `matCxR<f32>`:
`Mat2`, `Mat3`, `Mat4`, made with `mat4(x, y, z, w)` from its columns, `Matrix::zero()` or
`Matrix::identity()`. A matrix times a vector of `C` numbers is a vector of `R`; a
`Matrix<K, R>` times a `Matrix<C, K>` is a `Matrix<C, R>`. The sizes are in the type, so
multiplying ones that don't fit is a type error, saying what does:

```
error: can't apply `*` to `Matrix<2, 4>` and `Matrix<4, 4>`
     ┆ `Matrix<2, 4>` has `*` with `Vector<2, f32>`, `Matrix<C, 2>` or `f32` on the right
```

Also `+`, `-`, `* f32`, `transposed` (a `Matrix<R, C>`), `at(column, row)`, and for `Mat4`
the transforms: `translation`, `scaling`, `rotation_x/y/z`, `perspective` (depth 0 to 1, as
WebGPU has it) and `look_at`. Points are `vec4(p, 1.0)` and directions `vec4(d, 0.0)`.

As a uniform, a matrix is `Uniform::Matrix`: its columns, each 16 bytes after the one before
(an `array<vec4<f32>, C>`, each column cut to its `R` numbers in the shader). On the GPU its
operations are std's own code, translated like any other.

## Textures

A `shader::Texture` among the uniforms is a texture to sample: `u.image.sample(uv)` gives its
colour at `uv` (each from 0 to 1), and `get(p)` its pixel at column and row `p`, unfiltered.
`Texture<T, S>` says what a shader reads a pixel as, `T`, a `shader::Texel` (`Color`,
`Color<Translucent>`, the default, `Color<Linear>`, `f32`, `Vec2`, `Vec4`), and how it's kept,
`S`: `shader::Byte` (each channel a byte from 0 to 1), `shader::Half` and `shader::Float` (16- and
32-bit floats), as many channels as `T` has; `shader::Rgb10A2`, 10 bits for each of a colour's channels and 2 for its alpha in 4 bytes, for a `Color`, `Color<Translucent>` or `Vec4` from 0 to 1 that wants finer steps than a byte's (a packed normal), alpha in four steps, drawn to but not stored to by a kernel; a mask in one byte is `Texture<f32, shader::Byte>` and a pair of halves `Texture<Vec2, shader::Half>`; or, for a picture loaded, compressed in blocks of 4
by 4 pixels: `shader::Bc1` (a `Color` or `Vec4`), `Bc3` (with alpha), `Bc4` (an `f32`), `Bc5` (a
`Vec2`: a normal map's x and y). Left out, `S` is `T`'s own: bytes for colours a screen shows,
`Half` for light, `Float` for numbers, as the CPU has them. A picture loaded with
`gpu.load(path)` or `gpu.texture_of(&picture)` is kept as its type says,
`let stone: shader::Texture<Color, shader::Bc1> = gpu.load("stone.png")?`, as bytes where the GPU
has no blocks; one whose kind is found out when it's loaded, a model's, is a
`Texture<T, shader::Chosen>` from `gpu.load_as(path, shader::Stored::Bc5)`. It's bound on its own, used where it's named, since WGSL
can't put a texture in a struct; helpers take a `&shader::Texture`. A struct of the program's own
among the uniforms can hold one, and reading it there reads the binding. One of the uniforms can't be
kept in a variable, and only the GPU samples one: on the CPU, `sample` fails. A struct the uniforms hold twice can't have its texture read, which is said
where it's read.

**In a buffer.** A texture among the uniforms is bound on its own, and there's room for 48 of those and buffers together. One
anywhere else, in the items of a `shader::Buffer`, passed on by a vertex shader, kept in a variable from either, is its `id`, width
and height, and is found by its `id` in one list of every picture loaded: `materials.clamped(i).colour.sample_smooth(uv)`. So a
buffer of materials holds as many as it likes, each pixel can pick its own, and nothing is bound for each. `sample_smooth` wants one
texture for a whole triangle. A texture of nought is a white pixel. In WGSL the list is `som_textures`, a
`binding_array<texture_2d<f32>>` at group 1, binding 0, and a shader that reads it says so in a line of its own, `// textures`, for
the host to bind it. It's of pictures loaded: not of textures drawn to, nor of whole numbers, and a browser has no such list. A struct
that holds a texture is among the uniforms or in a buffer, not both in one shader.

**Written by a kernel.** `texture.written()` is the texture for a kernel (or a fragment
shader) to store to, a `shader::Written<T, S>`: `out.set(p, value)` makes pixel `p` `value`, and
past an edge does nothing. It has no `get`: a pass writes a texture or reads it, never both,
as WebGPU has it, and binding one both ways stops the program. Only a texture kept as a kernel
can write it has `written()`, `S: shader::Writable<T>`: four channels of bytes or halves, or floats
of any, made by `gpu.blank`. A mask in one byte, `Texture<f32, shader::Byte>`, has none, and is
drawn to instead.

```
let light: shader::Texture<Color<Linear>> = gpu.blank(w, h)
let lit = light.written()
gpu.each((w * h) as usize, (i) => {
    let p = vec2i(i as i32 % w, i as i32 / w)
    lit.set(p, linear(1.0, 0.5, 0.0))
})
// The next pass reads `light`.
```

**A struct of textures.** A material whose fragment shader gives a struct draws each field to a
texture of its own, at once, when they're the fields of a struct marked `@Targets`, with one
`shader::DepthMap` among them for the depths the draw is tested against. Each texture is kept as its
own `Texture<T, S>` says (`Texture<Vec2, shader::Half>`, `Texture<f32, shader::Byte>`,
`Texture<Color<Translucent>, shader::Rgb10A2>`), and has no depth of its own. The fields of what the
fragment shader gives go to the textures in the order the struct has them, which is checked the
first time it's drawn: how many, and how many numbers each is (a colour of three goes to a texture of
four). A `Texture<u32>` is kept as 32-bit unsigned integers (`shader::Unsigned`) and a `Texture<i32>`, `<Vec2i>` or `<Vec4i>` as signed ones (`shader::Signed`), which a fragment shader gives as a `u32`, `i32`, `Vec2i` or `Vec4i`: for what is packed into bits and read back exactly with `get`; they aren't sampled. The depth map of a struct of textures is *reversed* (`DepthMap::reversed`): the greater depth is the nearer, 0 is what's not drawn, and a vertex shader gives it by `Camera::clip_reversed`. Floats are finest near 0, so a far depth keeps its fineness, which a depth that is 0 at the near plane and 1 at the far doesn't (the depth maps of `gpu.depth_map`, which a shadow map is, are that).

```
@Targets
struct Surfaces {
    pub depth: shader::DepthMap
    pub normal: shader::Texture<Vec2, shader::Half>
    pub rough: shader::Texture<f32, shader::Byte>
}
let mut surfaces: Surfaces = gpu.targets(width, height)    // gpu.fit_targets(&mut surfaces) each frame
material.draw(gpu, &mut surfaces, &mesh, uniforms)         // the first draw of a frame clears all of it
// a kernel reads a field at a time: surfaces.normal.get(p), surfaces.depth.load(p.x, p.y, 0)
```

**Three ways to sample.** `sample(uv)` is the nearest pixel of the whole picture (clamped at
the edges): for pixel art, and data in a texture. `sample_smooth(uv)` is for a surface seen
from any distance: blended between pixels, and between **mipmap levels** (the picture half as
big, and again, down to one pixel) as big as a pixel of what's drawn, and sharper at a slant
(8× anisotropic), the texture repeating past its edges. `sample_lod(uv, lod)` is the same at a
level of your own, 0 the whole picture, and works anywhere, a kernel or an `if` too.

A texture has its mipmap levels if it was loaded from a picture (`gpu.load`, `gpu.texture_of`);
`gpu.texture` and `gpu.load_texture`
keep the picture alone, and any level asked of them is the picture. Each level is the average
of the four pixels it comes from, taken as the screen shows colours (in squares, near enough
linear light), so a far-off texture isn't darker or lighter than it is close. `sample_smooth`
judges the level from the pixels beside it, as GLSL's `texture` does, so it belongs in a
fragment shader where every pixel of a triangle gets to it, not in an `if` some don't take:
the shader is made without WGSL's check of that (`diagnostic(off, derivative_uniformity)`),
and a pixel at a branch's edge gets the wrong level. Look a texture up before a `discard`, not
after one.

The two samplers are bindings 1 (nearest) and 2 (smooth); each texture and buffer comes after,
from binding 3.

## Grids: the same data on both sides

`shader::Grid` is a grid of numbers from 0 to 255, `Grid::of(w, h, &cells)`, kept on the CPU and
loaded onto the GPU as `grid.texture` (`gpu.load_grid(&mut grid)`, a pixel per cell, the
number its red). Both a `Grid` and a `Texture` are `shader::Cells`, with `cell(x, y)` (0
outside), so code written for any `M: shader::Cells` runs on both:

```som
fn raycast<M is shader::Cells>(map: &M, pos: Vec2, ray: Vec2) -> Hit { … map.cell(x, y) … }

raycast(&g.level, a, dir)          // the game: line of sight, against its Grid
raycast(&u.map, u.camera.pos, ray) // the shader: the same function, on the texture
```

On the GPU, a texture's `cell` is `textureLoad`; on the CPU, only a `Grid` has cells to read.
`example/shooter` draws and collides with one level this way.

## `@if GPU`: the GPU is a system

The GPU is treated like an OS in `@if WINDOWS { … }`. `som::wgsl` declares WGSL's built-in
functions (`extern "wgsl" { … }`), which exist only on the GPU, as `som::c`'s exist only on
the OSes. Code picks with `@if GPU`:

```som
pub fn sin(rads: f32) -> f32 {
    @if GPU { return wgsl::sin(rads) } else { return c::sinf(rads) }
}
```

What can run where is worked out over the call graph by the same check as for OSes
(`driver/src/targets.rs`): a function named where a shader is asked for,
`shader::fragment(chatty)`, has to run on the GPU, so one that reaches
`c::printf` is reported with the chain, `chatty → helper → println → c::printf`, and calling
`wgsl::floor` from `main` is reported as not available on `macos`. A function passed on to be
asked for in generic code, as `Material::new(vertex, fragment)` does, isn't seen by it: the
shader compiler says what it can't compile, without the chain.

Unlike an OS `@if`, `@if GPU` isn't decided while loading, because a shader is compiled for
both in one build: for the GPU by `shader::fragment` (or `vertex`, or `compute`), and for the CPU as an ordinary function.
Both branches are resolved and type-checked (`Ast::gpu_ifs`); lowering makes a GPU copy of
each function a shader reaches (`Mir::gpu`), taking the GPU's branch there and the other
branch in the CPU's copy. C codegen leaves the GPU copies out. On the GPU, an OS `@if` takes
the target's branch.

`@if` is a statement, so a function written this way `return`s from both branches.

## What else can't be on the GPU

These are errors from the translator, reported where the shader reaches them and through
which calls:

- Text, pointers, slices, raw memory (`List`, `string`, `Rc`, …).
- 64-bit numbers and 8/16-bit integers. `usize` becomes `u32`.
- Failing (`panic`, `assert`), recursion, function values, and keeping a reference rather
  than passing it to a call.

## How it's compiled (`crates/compiler/shader`)

`shader::vertex`, `shader::fragment` and `shader::compute` are standard library functions the
compile-time interpreter recognises (`Mir::wgsl`): lowering records which shader each instance
is for, and which stage the request says it is (`Mir::stages`), because a
function passed by name holds no value. The driver compiles each with
`som_shader::wgsl(mir, entry)` and gives each instance a body returning the source.

The translation is MIR → WGSL, function by function:

| MIR | WGSL |
|---|---|
| struct / enum / optional / range | struct (an enum's tag is a `u32`; its members most aligned first, since its layout is the GPU's own) |
| `Vector<N, T>`, `[T; 2..4]` | WGSL's own `vecN<T>`; std's `+ - * /` (of two vectors, or a vector and a number either way round), `.x`/`.xy`…, `magnitude`, `normalized` are WGSL's operators, swizzles, `length` and `normalize`; `vec3(0.5)` is `vec3<f32>(0.5)`; `dot`, `cross`, `mix`, `clamp`, `min`, `max`, `abs`, `pow`, `sqrt`, `floor`, `ceil`, `fract`, `exp`, `sin` and `cos` are WGSL's functions, given vectors for a number where WGSL wants them |
| `[T; N]` | `array<T, N>` |
| a `@const` | a struct or array one: a WGSL `const` of the same name, declared once (`const BALLS: array<Ball, 3> = …`), or a `var<private>` if it has padding before a packed `vec3`, which naga's Metal backend writes as a constant Metal refuses (`validate::metal_breaks`), and a variable only ever holding it read as it (`BALLS[i]`, not a copy first); a number or vector one: its value, written where it's used. One `shader::fragment(f)` needs while constants are still being worked out is worked out first |
| `&T` param | `T` (a copy: nothing changes it during the call) |
| `&mut T` param | `ptr<function, T>`, given `&place` and read through `(*p)` |
| local reference | the place it refers to, written out; indexes it reads are copied where it's made |
| `if`, `while`, `loop`, `for`, `match` | `if`/`else` and `for (;;)` with `break`/`continue`, laid out by dominators (`structure.rs`) |
| what can't be laid out that way (a `break` out of two loops) | `switch` on the next block, inside `for (;;)` |

## Not yet

- A vertex shader without a fragment shader written as a closure; `shader::Shaders` drawn to
  depths.
- Index buffers of `u16`s, more than one vertex buffer; a number of draws the GPU counts, in place of leaving some
  of a list's out (`choose`).
- The facing in a fragment shader taking what's passed on (the pixel is `shader::pixel()`).

## Next

See TODO.md, "Shaders".
