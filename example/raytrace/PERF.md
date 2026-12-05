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

On a GPU with ray queries, `libs/wgpu` builds a BLAS for each mesh and a TLAS of what's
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
was hit matches as well, on all 1,113 back-side hits in `raytrace`. The Mac stays on the walk:
wgpu has no ray queries on Metal, and Homebrew's wgpu-native lacks the functions, which link
`@weak`.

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

## Tried and dropped

- **Not zeroing the walk's stack** (2026-12-04): leaving out `stack = array<u32, 32>(0u, …)`,
  which WGSL's own zeroing of a `var` would seem to make redundant, made frames slower,
  24 → 34 ms. Kept.
- **Handing the walk its stack as an argument** (2026-12-04), `walk(…, stack: [u32; N], …)`:
  the array is copied into the function, 20.7 → 22.8 ms. The walk is given only the size, a
  `Stack<N>` with no data, and makes its own.
