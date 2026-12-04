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

## Tried and dropped

- **Not zeroing the walk's stack** (2026-12-04): leaving out `stack = array<u32, 32>(0u, …)`,
  which WGSL's own zeroing of a `var` would seem to make redundant, made frames slower,
  24 → 34 ms. Kept.
- **Handing the walk its stack as an argument** (2026-12-04), `walk(…, stack: [u32; N], …)`:
  the array is copied into the function, 20.7 → 22.8 ms. The walk is given only the size, a
  `Stack<N>` with no data, and makes its own.
