# Ray tracer performance

Each optimisation's effect on `example/raytrace`: a 1280 × 720 window, 6402 triangles in
3 meshes, 9 placed. Measured on the Apple M-series Mac this is developed on.

- **Frame**: mean wall time of frames 20 to 120 of a plain `som run`, three runs.
- **GPU pass**: the fullscreen pass's time in `som run --profile`. Tallies slow it down, so
  compare it only with other profiled runs.
- **Sent**: bytes copied to the GPU each frame, from `--profile`.

| change                                 | frame    | GPU pass | sent      | Matrix::multiply loops a pixel |
|----------------------------------------|----------|----------|-----------|--------------------------------|
| baseline: structurer fix, no switch    | 67–72 ms | 98.3 ms  | 383.8 kB  | 57.8                           |
| `Matrix` ops as WGSL `matCxR<f32>`    | 62–64 ms | 71.9 ms  | 383.8 kB  | 0                              |
| scene tree only re-sent each frame     | 63–64 ms | 71.3 ms  | 0.9 kB    | 0                              |
| stack 64 → 32, depth kept by the build | 24–26 ms | 58.9 ms  | 0.9 kB    | 0                              |
| each node read once (+ structurer fix) | 24.5–25 ms | 48.6 ms | 0.9 kB    | 0                              |
| scene stack 16, mesh stack 32          | 20.7–21 ms | –      | 0.9 kB    | 0                              |

## On an NVIDIA GeForce RTX 5070 Ti (Linux, Vulkan)

Frames timed with `SOM_VSYNC=0`, as waiting for its 165 Hz screen holds every frame to 6.05 ms.
The stack's size, which decides the speed on the Mac, hardly matters here.

| scene stack / mesh stack                | frame      |
|-----------------------------------------|------------|
| 32 / 32 (as of "read each node once")   | 4.0–4.1 ms |
| 16 / 32                                 | 4.0 ms     |
| 8 / 32                                  | 4.0 ms     |
| 16 / 16                                 | 3.8–3.9 ms |

On the Mac the same: 24.5, 20.7–21.7, 20.5–21.3 and about 20 ms.

Kept: scene stack 16, mesh stack 32, which the RTX runs at 4.0 ms.

## Heavy scene: Crytek Sponza (`example/sponza`)

262,267 triangles in 381 parts, nothing moving, the same sun-shadowed shading. Frames 20–120 timed,
the GPU's picture checked against the CPU's (14,399 of 14,400 pixels agree on the Mac, 14,398 on
the RTX). Short stacks with restarts (Laine's restart trail: the stack keeps only the newest
entries, and when it runs dry the walk starts again from the root, skipping what it's done) against
the full stacks kept above, 2026-12-05:

| walk, scene stack / mesh stack | Apple GPU (Metal) | RTX 5070 Ti (Vulkan) |
|--------------------------------|-------------------|----------------------|
| full stacks 16 / 32 (kept)     | 168 ms            | 6.41 ms              |
| restart trail 16 / 32          | 207 ms            | 6.75 ms              |
| restart trail 16 / 8           | 211 ms            | 4.69 ms              |
| restart trail 16 / 4           | 195 ms            | 4.81 ms              |
| restart trail 8 / 4            | 186.5 ms          | 4.67 ms              |
| restart trail 4 / 4            | 187 ms            | 4.71 ms              |

On the small scene above the trail made no difference on the RTX (3.7–4.1 ms) and cost the Mac
about 2 ms.

Kept: the full stacks. The trail walk is on branch `ray-trail`, to come back as a variant the
host picks per GPU once tracing shaders are compiled more than one way (the hardware tier).

## Hardware ray queries (2026-12-05)

On a GPU with ray queries, `packages/wgpu` builds a BLAS for each mesh and a TLAS of what's
placed, and draws each shader's copy compiled for such a GPU: `Traced::trace` and `blocked`
ask the acceleration structure (`rayQueryInitialize`) instead of walking the trees. wgpu-native
29 exports none of this, so it comes from the fork the flake builds (`Somfic/wgpu-native`,
branch `ray-tracing`). `SOM_RAY_QUERIES=0` turns it off for comparison. RTX 5070 Ti, frames
20–120:

| scene       | walking the trees | ray queries |
|-------------|-------------------|-------------|
| `raytrace`  | 4.0 ms            | 3.1–3.3 ms  |
| Sponza      | 6.48 ms           | 3.65 ms     |

The GPU's picture still matches the CPU's: 14,396 of 14,400 pixels on both scenes. Which side
was hit matches as well, on all 1,113 back-side hits in `raytrace`. On the Mac, Homebrew's
own wgpu-native lacks the functions, which link `@weak`, so it walks the trees; the fork comes
as `brew install somfic/tap/wgpu-native-ray-tracing`.

## Timing the GPU, not the frame (2026-12-05)

With ray queries the RTX spends most of a frame waiting for the screen, not tracing. With
`SOM_VSYNC=0` and an empty fullscreen shader, a frame still takes 2.3–2.6 ms, nearly all of it
in `wgpuSurfaceGetCurrentTexture`, while the shader's pass takes 30 µs. "ms a frame" stopped
showing tracing gains, so benches now also give the shading pass's own time on the GPU, from
`wgpu::Shader::time_ms`. That reads the pass's timestamps the way `Kernel::time_ms` does; both
now share one `Timer`. Frames 20–120:

| scene, GPU            | tracing                 | frame    | shading on the GPU |
|-----------------------|-------------------------|----------|--------------------|
| `raytrace`, RTX       | walking the trees       | 4.11 ms  | 1.18 ms            |
| `raytrace`, RTX       | ray queries             | 3.21 ms  | 0.14 ms            |
| Sponza, RTX           | walking the trees       | 6.89 ms  | 5.15 ms            |
| Sponza, RTX           | ray queries             | 3.78 ms  | 0.56 ms            |
| `raytrace`, Apple GPU | walking the trees       | 21.0 ms  | 21.3–22.5 ms       |
| Sponza, Apple GPU     | walking the trees       | ~165 ms  | ~162 ms (shown)    |

The RTX window is 1263 × 1293 (1.63M pixels, a camera ray and a shadow ray each), so Sponza with
ray queries is about 3.3M rays in 0.56 ms. On the Mac the window is 2560 × 1440. Ray queries
trace 8–9× faster than walking the trees, which frame times had shown as only 1.3–1.8×.

The bench also counts frames whose window was hidden (`Gpu::shown` false: macOS says
`Occluded`). Those draw nothing, so they're left out of the GPU average. On the Mac,
Sponza's window often opens behind the terminal, and while it's hidden, passes ran slower
(~270–310 ms), so Mac Sponza numbers count only with 0 frames hidden.

## Path tracer: hand-written shapes against meshes (2026-12-05)

`example/pathtracer` intersects its Cornell box by hand: 5 walls and 3 exact spheres, a few
multiplications each. `example/pathtracer2` is the same box as meshes in a `ray::Scene`: a quad
per wall and for the light, and one ball mesh (48 × 96, 9,216 triangles) placed three times,
about 27,700 triangles in all. Its rays go through `Traced::trace`, and the light reaching each
bounce through `blocked`. The pictures match. Up to 10 bounces per path, one path per pixel per
frame; the tracing kernel's time on the GPU (`Kernel::time_ms`), frames 20–120:

| GPU                                 | hand-written | meshes, walking the trees | meshes, ray queries |
|-------------------------------------|--------------|---------------------------|---------------------|
| RTX 5070 Ti (1263 × 1293 points)    | 0.55 ms      | 35.8 ms                   | 1.31 ms             |
| Apple GPU (1280 × 720 points)       | 35.8 ms      | ~720–1040 ms              | —                   |

Eight hand-written shapes are the best case for code written by hand, and the trees can't beat
them. On the RTX, ray queries are within 2.4× of them while tracing any mesh, and 27× faster than
walking the trees. Bounced rays go every way, which is far harder on the software walk than
Sponza's camera rays: about 65× the hand-written time on the RTX, 20–30× on the Mac. On the Mac
each pass takes most of a second, so the CPU runs far ahead and frame times there mean nothing.

## Sponza path traced (2026-12-05; was `example/sponza_paths`, now key 6 of `example/sponza`)

Sponza lit by a sun of real size (0.05 radians across) and the sky, up to 4 matte bounces per
path. At each bounce a shadow ray goes towards a point picked at random on the sun, so up to
8 rays a pixel, one path per pixel per frame, accumulated. The tracing kernel's time on the
GPU, frames 20–120, RTX 5070 Ti at 1263 × 1293 points:

| tracing           | kernel   | frame   |
|-------------------|----------|---------|
| walking the trees | 113.8 ms | 113.5 ms|
| ray queries       | 2.48 ms  | 4.4 ms  |

Ray queries are 46× faster here, and fit a 165 Hz frame. On the RTX the picture is clean after
about 25 s, a few thousand frames. On the Mac it's still grainy after 40 s.

Then, on the same kernel and GPU:

| change                                                     | kernel        |
|------------------------------------------------------------|---------------|
| ray queries, as above                                      | 2.48 ms       |
| without wgpu tracking each ray query's state               | 2.15–2.2 ms   |
| and Sponza's 381 parts merged into one tree, by `build`  | 1.34–1.38 ms  |
| walking the trees, the parts merged                        | 48 ms (113.8) |

- **Trusting the compiler's ray queries** (`wgpuDeviceCreateShaderModuleTrusted`, keeping the
  bounds checks and loop bounding): wgpu's naga otherwise wraps every ray query call in checks
  of the query's state, which only catch misuse, and the compiler only emits them in order.
  −0.3 ms, about 13%. Not on the web, which has no such call.
- **Merging meshes placed once, unmoved** (`ray::Merged`): Sponza's parts overlap, each its own
  tree (and BLAS) placed once, so a ray goes down many trees where one would do. `Scene::build`
  now merges the longest run of meshes, added one after another, that are each placed once by
  the identity: one tree over their triangles, which are already side by side, so nothing is
  copied, and built again only when the run changes. A hit on one still gives its own placed
  mesh, tag and triangle, through a `parts` buffer: three reads more, on the hits in merged
  meshes only. Both tiers gain: 1.6× with ray queries, 2.4× walking the trees; Sponza's
  camera rays 0.56 → 0.25 ms (ray queries) and 5.15 → 3.28 ms (walking), and on the Mac
  165 → 100 ms a frame. The parts other than the first must be left out of the scene's tree,
  not given empty boxes: a leaf traces each of its items, box or not, which first cost the
  Mac twice the time. The one loss: the Cornell box (`example/pathtracer2`), six walls of two
  triangles, goes 1.32–1.37 → 1.38–1.44 ms, the lookup costing more than one tree saves.
- **`Hit.normal`:** the hit triangle's normal in the world, given by `trace`, worked out of the
  triangle's corners. The examples no longer read the triangle themselves. It costs the same.

## Bounds checks: proven by som, not added by wgpu (2026-12-05)

Every buffer is `array<u32>` in WGSL, an item read a word at a time: a node of the trees is 8
reads. wgpu checked each one (naga clamps every index), which also kept Metal from putting
the reads together. Sponza on the Mac, a frame, walking the trees:

| wgpu's checks                                 | frame    |
|-----------------------------------------------|----------|
| all (before)                                  | 99 ms    |
| loop bounding alone                           | 81.5 ms  |
| none                                          | 69 ms    |
| loop bounding alone, and an `if` before each read the walk can't prove | 105.5 ms |
| loop bounding alone, and those reads `clamped` (kept)    | 84.3 ms  |

So wgpu now checks nothing but loops (`KEPT_CHECKS`), on every native shader, and som keeps
reads within their buffers itself:

- `Buffer::get(i)`, and the `Atomic` and `Shared` methods, `@require` their index within
  them: proven, they cost nothing, as a kernel's loop over `0..buffer.len` is. Otherwise the
  program checks first, as with a `List`.
- `Buffer::clamped(i)` reads any index, past the end the last item, with a `min`, for one
  that can't be proven, such as a node's child read out of the nodes. A check and a branch
  before each such read cost more than wgpu's checks did (105.5 ms): the read waits for the
  branch. The graphics library makes each buffer one item long at least, so it's in bounds.
- `Image::get` and `textureLoad` keep the position within the image or texture, as
  `Image::sample` always did. A kernel's own item is already only read and written below its
  buffer's length.

The trees' walk reads its nodes, items, placed meshes, triangles and parts `clamped`: 99 →
84.3 ms on the Mac, 3 ms off reading them unchecked. On the RTX nothing changes: Sponza's
camera rays 3.34 ms walking the trees and 0.24 ms with ray queries, raytrace 1.25 ms (1.23
before, the same day). Loop bounding, 12 ms more on the Mac, stays: without it a loop that
never ends is undefined, and the GPU's compiler may do anything with it.

## Where a ray's time goes (2026-12-05)

Counted on the CPU through the same `Packed` layout, every pixel of the Sponza view at 640 ×
360 (a counting copy of the walks): a camera ray reads 113 nodes, but gets to only 2.5 leaves
and tests 7.4 triangles. A shadow ray reads 88 nodes, 2.2 leaves, 6.9 triangles. Even the
plain floor costs 60–80 reads a ray; the most, over 250, are where columns and curtains
overlap. The scene's own tree is one leaf, all of Sponza merged. So it's the steps down the
tree that cost, about 22 branches for each leaf reached (it's 16 to 18 deep), not triangles.

## Spatial splits (2026-12-05)

Stich, Friedrich and Dietrich's split BVH, in the build of each mesh's tree (and the merged
one): where the best split by middles leaves its two sides overlapping (by more than 10⁻⁵ of
the area around everything), a split by place is tried too, 12 slices along the branch's
longest side, each box across the cut going to both sides, clipped to each. The cheaper by
the surface area heuristic wins, as long as each side holds fewer than the branch, so the
depth stays within the stack. Up to 3 in 10 items more; Sponza takes 30% (340,947 for
262,267 triangles), and allowing more doesn't make it take any more. The scene's own tree,
over placed meshes, isn't split: a mesh in two leaves would be walked twice.

| Sponza                         | before   | spatial splits |
|--------------------------------|----------|----------------|
| nodes read, camera ray         | 113      | 86.6           |
| nodes read, shadow ray         | 88       | 70.5           |
| triangles tested, camera ray   | 7.4      | 6.7            |
| the merged tree's build        | 52 ms    | 119 ms         |
| Mac, a frame                   | 84.3 ms  | 70.2 ms        |
| RTX walking the trees, camera rays | 3.34 ms | 2.67 ms     |

`example/raytrace`'s few big meshes are the same either way, on both (20.5 ms on the Mac,
1.25 ms on the RTX), as are ray queries (0.25 ms): the hardware builds its own.

## Smaller steps from the papers (2026-12-05)

Three of the steps the literature suggests for a GPU's walk, each kept:

- **A fused box test.** The ray's origin times its inverse direction is worked out once a
  ray, so each slab is `low * inverse - scaled`: one fused multiply-add a side, not a
  subtraction and a multiplication.
- **A branch's two boxes side by side.** The branch's `start` names its first box, the
  second right after it, so the two are read from one place, not two far apart.
- **Buffers read 16 bytes at a time.** A buffer whose items are a multiple of 16 bytes and
  that nothing writes is declared `array<vec4<u32>>`, each item loaded in whole parts (a
  node in two loads, not eight). Indices as `i32` rather than `u32` changed nothing.

| Sponza, walking the trees          | before   | fused test | side by side | 16-byte loads |
|------------------------------------|----------|------------|--------------|---------------|
| Mac, a frame                       | 70.2 ms  | 67.3 ms    | 65.5 ms      | 65.8 ms       |
| RTX, shading on the GPU            |          | 2.74 ms    | 2.58 ms      | 2.28 ms       |

The M1 already joins neighbouring loads by itself; the RTX doesn't.

**Triangles in their leaves' order.** Beside `order`, each mesh's triangles are laid out
again as its tree's leaves have them, each with which triangle it is (48 bytes, three
16-byte loads), so a leaf's triangles are read one after another, with no read of `order`
first to find each. The walk hands its `meet` the place, not the item; the scene's own walk
still reads `order` for the placed mesh. The triangles as they were stay, for ray queries.
Mac 65.5 → 62.0 ms a frame; RTX shading 2.28 → 2.14 ms; ray queries unchanged (0.24 ms).

Ray queries on the Mac (Metal) work through our wgpu-native fork, once wgpu-hal makes every
bottom level structure resident (`useResource`) where a bind group holds a top level one:
Sponza in 34.3 ms a frame, against 67 walking the trees, 14,393 of 14,400 pixels agreeing
with the CPU. The fix is the fork's commit 1f4b2a2 (a vendored wgpu-hal), which the flake
pins and `somfic/tap/wgpu-native-ray-tracing` builds.

## A G-buffer for Sponza (`example/sponza`, 2026-12-05)

Primary visibility is rasterised now, and only the shadow ray is traced. One mesh of all the
triangles (flat normals, part and triangle per corner) is drawn by `Material::targets` into an
`Image<Surface>` (position, normal, part, triangle: 40 bytes a pixel, which needs the
adapter's colour-attachment limit asked for in `open_device`), packed by a generated compute
pass, and a kernel reads it with `get` and traces the shadow ray. At 1280×720 on the RTX, GPU
and CPU agreeing on 14394 of 14400 pixels, 14058 of them on the same triangle; the lit
picture is within 0.01 of the one-kernel tracer on 14387 (the rest silhouettes).

| | shading kernel | whole frame |
|---|---|---|
| ray queries, camera + shadow ray in one kernel | 0.24 ms | 0.69 ms |
| ray queries, G-buffer | 0.09 ms | 1.16 ms |
| software walk, camera + shadow ray in one kernel | 2.13 ms | 2.75 ms |
| software walk, G-buffer | 0.90 ms | 1.74 ms |

The kernel is 2.4× cheaper in software, as dropping the camera rays (113 node reads against
88 for the shadow ray) said it would. But the raster pass itself takes about 0.6 ms
(`--profile`, 786k vertices since flat normals can't share them), and the pack a little more,
so with hardware ray queries, where a camera ray costs next to nothing, the frame got
slower, and in software it's 1.6× better, not 2.4×. The Mac has no ray queries, so it's the
software figure that counts there. Ways to shrink the raster and the pack: shared vertices
with the normal from the position's derivatives, a smaller G-buffer (depth, an octahedral
normal and the ids: 16 bytes, position rebuilt from depth), and kernels reading the
textures directly instead of packing them.

### With the model's textures (2026-12-05)

The G-buffer gained `albedo`: each of Sponza's 25 materials is drawn with its `map_Kd` picture
(24 of them, PNGs decoded by SDL3), its `Kd` and its `map_d` mask (`gpu::discard()`, for the
leaves and chains), one draw each into the same image, packed once when a kernel reads it.
`packages/rndr/gbuffer` does this for `example/sponza`, whose key 6 path traces (this was `sponza_paths`): each
path starts from the G-buffer's surface, jittered by a Halton offset per frame, and keeps each part's
average colour (a buffer, `Model::colours`) for the bounces after. At 1263×1293 (1.64M
pixels, not comparable with the 1280×720 rows above):

| | whole frame | lighting kernel |
|---|---|---|
| ray queries | 2.6 ms | 0.12 ms |
| software walk | 3.2 ms | 0.73 ms |

`--profile` puts the 25 draws' fragment pass at about 1.6 ms a frame, so the raster, not the
tracing, is what a frame is made of now; the pack pass is the other part, and isn't broken out.
The shadow rays still see a masked leaf as solid.

## Tried and dropped

- **Holding the last box a ray left in registers rather than on the stack** (2026-12-05):
  72.5–76 ms against 67 on the Mac. Its extra selects cost more than the stack read saved.
- **Getting the screen's texture late, so the GPU traces while the CPU waits for it**
  (2026-12-05): `frame()` would stop asking for the texture, and the first draw to the screen
  would send what's recorded before blocking. Timed on the RTX, the wait was in that call
  (3.4 of a 3.7 ms frame) but the frame was the same with it as without: 4.0 ms either way,
  over 3 runs of 200 frames each. The GPU's work already overlaps the wait. The path traced
  Sponza's frame stays at 4.0 ms whether tracing takes 1.4 ms or, fullscreen at 2560 × 1440,
  2.9 ms. An empty frame is 2.7–3.0 ms, one cheap shader 2.7 ms. Asking for 3 or 4 frames in
  flight (`desiredMaximumFrameLatency`) changed nothing either. So on niri the RTX has about
  4 ms of GPU time a frame to fill before the frame gets any longer.

- **Spatial splits bounding each part of the triangle, not of its box** (2026-12-05): a
  slanted triangle's part on one side of a cut is smaller than its box's part. On Sponza,
  whose big triangles are mostly square to the axes, 70.2 → 69.5 ms on the Mac, with
  camera rays reading as many nodes and shadow rays a few more, for twice the build (233
  ms) and a second way to build a tree. Kept to boxes.

- **Bigger leaves** (2026-12-05): leaves of 8 items instead of 4 read 109 nodes a camera ray,
  not 113, but test 13.7 triangles, not 7.4: the Mac's Sponza 84.3 → 91.5 ms. Leaves of 16,
  106 ms. One level less saves little, as each leaf reached is still most of the way down.

- **A walk without a stack for shadow rays** (2026-12-05): each node given a skip, the node
  after all those under it, in a buffer of their own, so `any` goes through the nodes in
  order, into a branch whose box it enters and past one it misses, with no stack to keep.
  The Mac's Sponza 84.3 → 86.7 ms; reading the skip only when it's needed, 93 ms, as that
  read then waits for the node's. The stack wasn't what a shadow ray paid for.

- **Both children's boxes in each node** (2026-12-05): the binary tree's branches as 64-byte
  nodes holding their two children's boxes (Aila and Laine's layout), leaves no longer nodes
  of their own, so a branch is one read and a leaf is tested where it's met. With wgpu's
  bounds checks on, the Mac's Sponza went 99 → 92.7 ms, but only as it read fewer checked
  words: with them off, binary 69 ms, these 74. A two-pass loop over the children cost far
  more (140 ms) than two copies of the leaf test, and so did testing the leaves in any order
  but the nearer first.

- **Four-wide trees** (2026-12-05): the binary tree, once built, collapsed into nodes of four
  children each (two levels, then splitting the biggest branch to fill free slots). The walk
  meets all four boxes at once, sorts them with a 5-compare network and pushes the far ones.
  The stack bound still holds, since each node spans at least two binary levels. Timed in
  software (`SOM_RAY_QUERIES=0` on the RTX; GPU and CPU agree throughout):

  | layout | Mac, Sponza a frame | RTX, Sponza | RTX, raytrace | RTX, path traced Sponza |
  |---|---|---|---|---|
  | binary (kept) | 100 ms | 3.28 ms | 1.18 ms | 48 ms |
  | 4-wide, 128 B nodes | 110 ms | 4.35 ms | 0.84 ms | 59 ms |
  | 4-wide, 68 B nodes, child boxes as bytes | 138 ms | 3.03 ms | 1.91 ms | |

  Only the small raytrace scene got faster with full boxes, and Sponza, the one that matters,
  got slower on both GPUs. The 68-byte nodes (a power-of-two step per axis, each child's box
  rounded outward to bytes) help the RTX's Sponza a little but cost the Mac 38%, and hurt
  scenes with one big box (raytrace's floor) since the bytes grow coarse. Dropped; with
  hardware ray queries the RTX doesn't walk our trees anyway.

- **The GPU giving the hit triangle's corners** (2026-12-05), ray query vertex return
  (`getCommittedHitVertexPositions`, wgpu's `EXPERIMENTAL_RAY_HIT_VERTEX_RETURN`, patched into
  the wgpu-native fork as commit f3a02e5), so `Hit.normal` needn't read the triangle buffer: on
  the RTX the path traced Sponza went 2.2 → 2.5 ms. Building the structures to allow it is
  free; it's the fetch that's slower than reading our own triangle. Dropped; the fork keeps
  the feature, the flake stays on the commit before it.

- **Not zeroing the walk's stack** (2026-12-04): leaving out `stack = array<u32, 32>(0u, …)`,
  which WGSL's own zeroing of a `var` would seem to make redundant, made frames slower,
  24 → 34 ms. Kept.
- **Handing the walk its stack as an argument** (2026-12-04), `walk(…, stack: [u32; N], …)`:
  the array is copied into the function, 20.7 → 22.8 ms. The walk is given only the size, a
  `Stack<N>` with no data, and makes its own.
