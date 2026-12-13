# Jolt and joltc, vendored

- `Jolt/`: Jolt Physics v5.7.0, https://github.com/jrouwe/JoltPhysics at
  `cf16769bb0ede9c45d57d06068ff0689e9702f5c`, MIT (`Jolt/LICENSE`). Only the library's own
  `Jolt/` folder is here, less `Compute/{DX12,MTL,VK}` and `Jolt.cmake`/`Jolt.natvis`, which
  only a CMake or Visual Studio build reads. To update, copy those folders over again.
- `joltc/`: joltc, Amer Koleci's C interface to Jolt, https://github.com/amerkoleci/joltc at
  `add2fadd57f06468c1a5f70d0833ad6cf669a95d` (2026-11-27), MIT (`joltc/LICENSE`). It
  builds against Jolt v5.7.0, the same. `joltc.h` and `joltc.cpp` are as upstream has them.
- `ext/`: ours, what joltc can't do from som (`jolt_ext.h` says each): a closest-hit ray with its
  normal and one for a swept shape (joltc gives every hit to a C callback), the points a body
  touches others at (the corners of where their faces meet, as the solver has them), a hinge for a
  ragdoll part, a joint's strength, a temp allocator and the once-a-process setup.
- `include/jolt.h`: the one header `use extern "jolt"` reads. It also says, with macros, that
  joltc's handle for each kind of shape is `JPH_Shape`, which C converts with a cast.

`make -C packages/jolt/libs/jolt -j` builds `build/libjolt.a`, Jolt and joltc and ext with the C++
runtime merged in (see the Makefile for why). Built as Jolt's CMake builds a release, except for
the AVX it turns on: SSE4.2 only, so one build runs on any x86-64.
