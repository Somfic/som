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
