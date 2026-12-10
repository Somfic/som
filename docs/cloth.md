# Cloth: techniques to add

*Plan. Clothes on a character, as a setting with a technique for each cost, the way the real-time renderer's
settings are (`graphics-settings.md`): each technique runs only when picked, and one that comes in more than one
cost holds a `Quality`. The code is `libs/cloth`, which knows nothing of the renderer, of glTF or of the physics
engine: a garment is plain arrays, and a body is the triangles it is pushed by.*

```som
pub enum Cloth { Skinned = 0, Vbd(Quality) = 1, Neural(Quality) = 2 }
```

| Technique | What it does | Rough cost, one garment |
|---|---|---|
| Skinned | the garment follows the bones, as the skin it was cut from does; nothing is simulated | none |
| VBD, Low | a coarse mesh, a few iterations, pushed by the body only | well under 1 ms |
| VBD, Medium and High | more iterations, and the cloth against itself | 1 to 2 ms |
| Neural (NeDO) | as near converged as the budget allows: layers that stay apart, nothing that jitters | several ms; for a strong GPU |

The costs are estimates, to be measured. A MacBook's low preset picks Skinned or VBD Low.

**Cloth is pushed by the body and never pushes back.** The setting changes how a character looks and never how
the game plays: a ragdoll falls the same in every technique.

## What VBD and NeDO share

Vertex Block Descent (Chen, Macklin et al. 2024) and the Neural Deformable Optimizer (Zhou, Zhou, Cao, Macklin
and Chen, 2026, <https://zhoujingyu.com/nedo/>, Apache-2.0 code) minimise the same thing: the incremental
potential of implicit Euler, inertia plus the cloth's elastic energy plus contact. A step is the same for both:

1. Predict where each vertex goes from its velocity and gravity.
2. Each iteration, the gradient of the energy at the current guess: stretching, bending, the body and the cloth
   itself.
3. A move of each vertex. VBD solves a 3 by 3 system for each vertex; NeDO asks a network of 114K weights (one
   round of averaging over the mesh's neighbours) for a direction and a step.
4. A projection that keeps any vertex from passing through the body or the cloth (NeDO's is "DAT", adapted from
   Newton).
5. The velocity is how far the step went.

Only 3 differs, so VBD is not work thrown away: the mesh, the energy, the contact and the projection are what
NeDO needs too, and it is a second step 3 over them.

## 1. A garment, drawn skinned (Skinned)

`cloth::Garment`: the rest positions, triangles, and each vertex's joints and weights. `Garment::cut` makes one
from a skinned body: the triangles of its skin held mostly by the joints the garment covers (`human::shirt`: the
trunk and upper arms), pushed out along their normals by a centimetre. It needs no asset; a garment from a file
replaces it later. The renderer draws it as one more skinned mesh of the character (`Character::wear`), so it
follows the ragdoll's pose as the body does.

## 2. VBD on the CPU

Against the body as it moves, a mesh of triangles skinned each step. The energy: stretching (a membrane over
each triangle), bending (each pair of triangles across an edge), the body as a contact energy. The cloth's
vertices are held where the garment is sewn (a collar, a waist) or not at all. On the CPU first, to have a
reference the GPU kernels are checked against.

## 3. VBD on the GPU

The same as `@compute` kernels: the vertices coloured so that no two of a colour share a triangle, each colour
solved at once. The quality: how many iterations, and how fine the simulated mesh is (a coarse one, with the
drawn mesh skinned to it, is the biggest saving there is).

## 4. The cloth against itself

Self contact for Medium and High: vertex against triangle and edge against edge, and the projection that keeps
them from passing through.

## 5. NeDO

The network as kernels, its published weights exported to arrays. Measured on the Mac before it is a default
anywhere: by the paper's numbers it is about 100K multiply-adds a vertex an iteration, 25 iterations a frame at
its 1/300 s step.

## Order

1 to 5, each usable when it lands: Skinned first, since it is the data everything after works on.
