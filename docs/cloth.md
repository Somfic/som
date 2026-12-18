# Cloth: techniques to add

*Plan. Clothes on a character, as a setting with a technique for each cost, the way the real-time renderer's
settings are (`graphics-settings.md`): each technique runs only when picked, and one that comes in more than one
cost holds a `Quality`. The code is `packages/cloth`, which knows nothing of the renderer, of glTF or of the physics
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

## 2. VBD on the CPU (done)

`cloth::Cloth` (`vbd.som`): a Newton step of each vertex in turn, on the CPU, the reference the GPU kernels are
checked against. What it took:

- **Energy**: a Saint Venant-Kirchhoff membrane over each triangle (its vertex Hessian in closed form), a spring
  across each edge two triangles share for bending, a penalty contact within the cloth's thickness. Each block
  is made positive definite, so every move goes downhill; a test checks every force and Hessian against finite
  differences.
- **Friction** on velocities after the solve, Coulomb's, as position-based cloth has it: without friction a sheet slides
  off a ball. VBD's, a force in the solve, was passed along a stiff cloth a vertex a sweep, and a floor sliding at
  1 m/s moved a sheet on it 2 cm in a second (8 cm at 1/300 s steps), where on its velocity the sheet moves as one.
- **A hard projection** out of what it lies on after every move, as NeDO's DAT is: the penalty alone let a sheet
  pulled tight over a ball sink 2 cm into it.
- **VBD's adaptive start**, a step begun from where gravity took each vertex the step before: from the inertial
  guess, 10 sweeps left a hanging sheet stretched by 1% (the fixed-iteration solver's usual sag).
- **Rayleigh damping**, of how a vertex moved against its neighbours (and against what it is tied to): converged,
  the cloth rang. Damping each vertex's own motion slowed a falling sheet to a crawl.
- **Anchors**: a vertex tied to a target with slack, a spring past it and a hard limit (a waistband that shifts
  and never falls off); a pin is one with no limit. The spring wants to be about as stiff as the cloth: one of
  50 N/m on cloth of 2000 never converged.
- **The body** as a `Surface`, triangles moved each step: each vertex is held out of the one nearest it, found once a
  step through the standard library's tree of boxes (`ray::Tree`, built once and refitted, its `nearest` walk the
  same on the GPU), as a plane that moves with it. Vertex against triangle only: a body's edges against the
  cloth's (fingers between cloth vertices) are still to do. Hardware ray tracing can't find what is nearest, but
  can find whether a vertex crossed the body between two steps, a ray from where it was to where it is.

## 2b. On the man (done)

The shirt is an entity of its own, a child of the man: `Garment` (its mesh, in the mesh space of the man's skin)
and `Clothing` (the technique, how fine its cloth is, how many sweeps, how loose its hem, and what to show to look
into it). The man has a `Wearer`, his skin made coarse. A `Wardrobe` steps them, and dresses a garment again only
when its mesh, or how fine or loose it is, changed (`World::changed`); it is a value the program holds, not a
component, as it writes the wearers' meshes while it reads the clothes'. A camera can ride a bone (`Mount`), so a
picture of a fall is framed the same each time (`SOM_VIEW=mount`).

`cloth::Worn` is the garment simulated: its triangles made coarse into a `Cloth`, each cloth vertex tied to where
the skin carries the garment vertex it is, the garment's own vertices hung from the cloth's triangles to be drawn.
What a patch of skin showing through the chest after a fall took to find and to fix (by a probe of the fall
without the GPU, and the debug views):

- **The file's winding.** A fifth of the shirt's triangles were wound against their normals: `skinned_mesh` now
  winds each to face as its normals do.
- **No offset in the cut.** The skin is creased finer than a centimetre (the shorts' folds, the navel, the
  armpits): pushed out 1 cm along its normals, a fifth of its triangles turned over, and 1 mm turned hundreds. The
  garment is the skin itself, and the cloth keeps itself off it.
- **The skin's own skinning.** The cloth carries the skin by the same dual-quaternion blend the renderer draws it
  with (`anim::skin_matrix`, moved out of the G-buffer).
- **Max distance and a backstop**, as NVIDIA APEX, Unity and Unreal's Chaos tie clothing to a skin: each vertex
  within a looseness of where the skin carries it (1 cm at the collar, 7 at the hem), and never further in than a
  plane 5 mm off the skin, put back after every move. The plane faces as the cloth's own triangles do at rest,
  carried by the skin: the skin's normal, across a crease the cloth spans, turned its triangles over.
- **Simplification that knows the skin.** A fold may not join vertices the joints carry differently (75% of their
  weights in common), nor leave a triangle facing against its corners' normals. Folded across the armpit, a
  triangle with a corner on the arm and two on the chest was stretched across the chest when the arm went up, in
  the body the cloth lay on and in the cloth.
- **Normals for drawing** from the cloth's vertices, blended as each drawn vertex hangs, facing the way the cloth
  does.
- **Drawn outside the skin** (`Worn::lie_on`): the drawn shirt hangs from a cloth of 3 cm triangles, and the skin
  drawn at full detail bulged through between them by up to a centimetre where a pose stretched it. Each drawn
  vertex records the point of skin it lies over at rest (within 5 cm), and each frame is pushed out to 3 mm
  outside that point as the skin is carried now, never pulled in, and left alone once it has gone 3 cm from over
  it. Nothing of the skin is hidden, so a cape lifting in the wind, or a garment falling off, shows the body under
  it (hiding the skin under clothes, as games often do, was tried and dropped for that). On the GPU this is a
  few lines of the cloth's vertex shader.

- **Tethers** (long range attachments, `Cloth::tether_to_nearest`): a vertex kept within 5% more than how far
  along the cloth it hangs from the nearest root, put back after each sweep before its anchor's limit and
  backstop, so the body wins. A worn garment tethers only what is tied looser than 10 cm, a cape's hem, to what is
  tied within 1.5 cm, its collar: closer, its limit holds it already, and a tether, pulled straight to its root
  and measured as the garment was put on, pulled the shirt into the chest when the arms went up and stretched it.
- **A backstop sphere** (`Anchor::radius`, Chaos's) is there for cloth driven stiffly to its targets, but a worn
  garment keeps the plane: its anchors are slack, and a vertex pressed onto a sphere of its own slides off it
  as off a dome, until its limit stops it, and the cloth bunches and buckles out.
- The band of skin at the stand-in shirt's hem is left: garments will be made with their own hems.

Still to do here: Offset Geometric Contact (Chen et al. 2025), bounds on each vertex's move that
keep a VBD step from passing through anything, with the GPU step.

## 3. VBD on the GPU

The same as the compute kernels: the vertices coloured so that no two of a colour share a triangle, each colour
solved at once. The quality: how many iterations, and how fine the simulated mesh is (a coarse one, with the
drawn mesh skinned to it, is the biggest saving there is).

Where it runs is a setting of its own beside the technique (`Clothing::device`: the GPU, or the CPU, which the
kernels are tested against), not a quality: both give the same cloth.

- **3a, the colours (done)**: `Cloth::colours`, greedy, the most connected vertices first: no two of a group share
  a triangle or a bend (about eight for a cloth of quads). The CPU sweeps a group at a time too, as the GPU will,
  so the two can be checked against each other. Found on the way, and fixed for both:
  - Contact is inelastic (`rub`): a vertex touching a surface keeps no speed away from it but the surface's own.
    Put back out of a surface over a step, that move had been taken for its speed, and a sheet on a box rose off
    it step by step.
  - The anchor's limit and backstop are put back last, after the colliders: a vertex driven more than halfway
    into the body in a fall was pushed out of the body's far side by its nearest triangle, 28 cm from where it
    is tied. A contact that faces against where its vertex is tied is ignored for the same reason, until
    Offset Geometric Contact (3e) keeps anything from going through.
- **3b, a kernel for a group (done)**: what solving a vertex reads goes through `Sheet`, a `Cloth`'s lists on the CPU
  and buffers on the GPU (`gpu.som`), so both run the same `solved`, `force_at` and projections (`solve.som`). Each
  group is a kernel that reads one buffer of positions and fills the other, the rest copied across.
  `Cloth::step_on` sweeps on the GPU between the CPU's `begin` and `finish`; a sheet falling on a ball and a floor
  stays within 2e-7 m of the CPU's over 30 steps.
- **3c, the body and the step on the GPU (done)**: `GpuSurface` (`body.som`) carries the skin by the palette, fits its
  tree again a level at a time (two buffers of boxes, from the deepest), and finds each vertex's contact through
  `ray::nearest` with the CPU's own `touch_near` (`Skin`, over a `Surface`'s lists or its buffers). The reach is
  each vertex's own (`reach_of`), the body's furthest move an atomic max. `GpuCloth::step` is the whole step on the
  GPU (where each starts, contacts, sweeps, velocities and friction, through `starts`, `facing_it`, `finished`,
  shared with the CPU), the anchors still the CPU's, and where it ends up read back for drawing until 3d. A sheet
  falling onto a skin that turns under it stays within 4e-5 m of the CPU's over 40 steps.
- **3d, the garment on the GPU (done)**: `GpuWorn` (`worn_gpu.som`) ties each cloth vertex to where the skin carries
  its garment vertex, steps the cloth (`GpuCloth::advance`), and draws: the cloth's normals (`cloth_normal_at`), and
  each drawn vertex hung from it and kept outside the skin (`hung_at`, `outside_of`, shared with `Worn::drawn`).
  The renderer draws it from there: `Gpu::moving_mesh` is a mesh whose corners are a buffer kernels write too,
  and `MovingMesh::follow` moves a character's worn mesh to those buffers. Nothing comes back to the CPU but for
  the debug views. Each step from the CPU's state matches within 1e-5 m but for one now and then where a vertex
  sits right on its slack or limit and the two go different ways by a rounding.
- **3e, Offset Geometric Contact against the body (tried, dropped)**. OGC (Chen et al., SIGGRAPH 2025) bounds each
  vertex's move in a sweep to γp = 0.45 of its distance to anything it could pass, cut back past that, and finds
  contacts again once 1% of vertices were cut back (its Algorithm 3); with no two things moving more than half
  the gap between them, nothing crosses. Its guarantee needs what it bounds against to start each step clear and
  to be moved only by the solve: the paper says so of a body driven by animation (penetration may come of the
  body moving), and for its cloth on a body uses a volumetric contact there, the guarantee being for cloth
  against cloth. Built against our body and colliders, on the CPU and the GPU:
  - The same in every direction, it froze a vertex the body moved onto (its distance, so its bound, nothing),
    and slowed sliding and draping at our step (1/60 s, 10 sweeps; the paper's are 1/200 to 1/1200 s and 20
    to 50): a vertex resting 4 mm off a surface moved 1.8 mm a sweep. One-sided (only towards the obstacle) the
    physics tests passed.
  - But the solve became hypersensitive: two runs a millionth of a metre apart parted by up to 10 cm in one step
    (5 millionths before), the CPU alone as much as against the GPU. Finding contacts again mid step was most
    of it (without it, 3.6 mm); cutting back and pushing out along the nearest point's direction were harmless
    alone, and something of the rest stayed.
  - Against the body, the backstop and the guard against contacts facing from the far side already keep what
    tunnelled out (3a). Dropped; OGC belongs with self contact (4).
- 3f, the switch: `Clothing::device` (done, the GPU by default; `SOM_CLOTH=cpu` in the level for the CPU), and
  `--profile`'s time for it.

## 4. The cloth against itself

Self contact for Medium and High: vertex against triangle and edge against edge, and the projection that keeps
them from passing through.

As Offset Geometric Contact (Chen et al. 2025), where its guarantee holds, the cloth being moved only by its
sweeps: offset geometry (each face offset along its normals by the contact radius, so contact forces are always
orthogonal to what they act on, continuous across edges and corners), vertex-facet and edge-edge contact sets
(its Algorithms 1 and 2, a sphere query of radius r_q = r plus the inertial move), the two-stage energy (quadratic
to τ = r/2, then logarithmic, C2), lagged friction, and the bound per vertex, the same in every direction,
with contacts found again at γe = 1%. On the GPU the count of vertices cut back is an atomic the kernels that
find contacts again read, keeping what they had when it is under, so nothing is read back. Watch, from 3e, how
sensitive the solve becomes with contacts found mid step, and check it with a nudged run as well as against
the CPU.

## 5. NeDO

The network as kernels, its published weights exported to arrays. Measured on the Mac before it is a default
anywhere: by the paper's numbers it is about 100K multiply-adds a vertex an iteration, 25 iterations a frame at
its 1/300 s step.

## Order

1 to 5, each usable when it lands: Skinned first, since it is the data everything after works on. 1, 2 and 2b are
done, but for Offset Geometric Contact, which comes with 3.
