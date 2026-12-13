# Volumetrics: fog, light shafts, lamp halos

*Plan and status. The path tracer follows light through the air as well as through solids; the real-time renderer will, in tiers from a cheap
analytic fog to a froxel grid lit by shadow maps or by rays. Both go by one description of the air, `scene::Fog`, which is part of the `Sky`:
the world is its sky, its sun and its air.*

## What the air is

A medium that takes some of the light that goes through it and scatters some of what it takes (single scattering, so far):

- `density`: how much light it takes in each unit of distance, at `floor`; `height`: how far up it takes to be 1/e as thick (0 for the same
  all through);
- `albedo`: the share of what it takes that it scatters on; `anisotropy`: which way (Henyey-Greenstein; 0.7 is a haze, which sends most of it forward);
- `range`: how far it reaches, which a ray that leaves the scene is followed.

Its optical depth along a ray is exact (`Fog::depth`, with `distance_at` its inverse), so the light it takes from a ray isn't noisy. It's the medium
`pbr::Medium` already follows inside a solid, everywhere.

**The world setting.** Next to the time of day there's a `Haze`: how much light the air takes from one end of the scene to the other along the
ground (an optical depth: 1 is about two thirds). It's never less than `HAZE_LEAST` (0.08), so the air is never quite clear and the sun always has
faint shafts. Since it's relative to the scene's size it means the same in a hall of 30 metres and a model in centimetres (`Fog::haze`).

**Shafts.** A multiplier on how much of the sun's and the lamps' light is scattered in the air (`Fog::shafts`, 1 as it is; the sky's ambient light isn't scaled), in both renderers, so that shafts and haloes can show in air thin enough not to haze the picture. It multiplies what's there: no air, no shafts.

**glTF.** `KHR_materials_volume` and `KHR_materials_scatter` (which `packages/model/gltf` reads) describe light *inside a solid mesh*: the path tracer already
renders those through `Medium`. No ratified glTF extension describes fog in the air or light shafts, so the world's air comes from the setting above.
A closed mesh with a scattering material and an index of refraction of 1 is already a local fog volume in the path tracer, which is one way to
author local volumes in a glTF later.

## Path tracer (the reference)

Done (`packages/rndr/reallife`, `fog_light`):

- Every stretch of a path through the air: the camera's to its first surface (or the sky), and each one after a bounce. The light that comes along
  it is taken by the air's exact transmittance; the air's own light is added by picking one place along the stretch, as likely as the air scatters
  there, and counting the light that comes to it (next event estimation) from the sun (its disc: soft shafts), one of the lamps, and the sky from a
  way at random, each by a shadow ray that the air takes light from on its way. The sun's and the lamps' light at a surface is taken by the air too.
- No fog (`density` 0) costs nothing: every one of these is behind `Fog::is_on`.

Not yet:

- Equiangular sampling for lamps (Kulla and Fajardo): a lamp's halo is noisy without it.
- Multiple scattering (a path that goes on from a scatter), a path that scatters in a local medium in the air, and a density that isn't a function of
  height alone (delta and ratio tracking).
- The first surface's own glow (`Surface::glow`, added after the filter) isn't taken by the air.

## Real-time renderer

| Tier | Technique | What it gets you | Cost |
|---|---|---|---|
| Fog | Analytic height fog tinted by the sky, and closed-form lamp halos (the integral of inverse-square light along the ray) | Depth haze, glow round lamps; no shafts, no shadowing | well under 0.1 ms |
| Froxel, low to high | A frustum-aligned grid (about 160 by 90 by 64): inject the sun (its shadow map), the lamps that have local shadow maps, and ambient from the light probes; reproject over time with jitter; integrate front to back; one lookup a pixel | Real shafts, shadowed local lights, any number of lights, local volumes; the cost doesn't go with the window's size | about 0.3-1 ms |
| Ray traced | The same grid with visibility from rays (1 or 2 a froxel) rather than the maps | Shafts through cut-outs and glass, no limit of 24 lamp maps | about 1-3 ms, with the shared denoiser (`graphics-settings.md`, item 8) |

**Lamps in the froxel tier.** A froxel samples a lamp's inverse-square light at one point and is a dozen pixels across, so a halo (which is brightest on the lamp, and very small) came out blocky. The lamps are not in the grid: each pixel takes every lamp's halo in closed form (`lamp_halo`, the analytic tier's), times how much of the lamp's light gets to the place on the ray nearest the lamp, by its shadow map or a ray as the Shadows setting says (`seen_halos`), so a lamp behind a wall has no halo in front of it. One lookup a lamp a pixel, for the lamps that have a shadow, and only where the halo is worth seeing. The 24 brightest lamps at the camera have a shadow map and use it; the others are looked up by a ray (they cast no shadow on surfaces, but a halo in front of the wall a lamp is behind is wrong). A halo under a three-hundredth of the pixel's own light is left out, not looked up. (A first version kept the lamps in the grid and had it take away what their shadows took, a negative light; the two did not agree on phase and range, and where they did not it showed as dark and blue patches.)

**Reading the grid at a silhouette.** A pixel reads the four columns round it at its own depth. A column whose surface is nearer than the pixel (the pixel is just past the edge of something near) has the inside of that surface in its froxels, where no light comes, so a pixel beside the edge went dark by as much as it took from it. Each column's own surface depth comes from the G-buffer (`column_reach`), and a nearer one is left out of the blend (`air_at`); if none is open, each is taken as far as its own surface goes.

Left out: screen-space radial-blur god rays. They need the sun on screen and break at its edges; worth it only as a very cheap fallback on a weak GPU
or the web, where the froxel's 3D textures and the 16-textures-a-shader limit would be a problem.

A setting like the others: **Volumetrics: Off, Fog, Froxel (quality), Ray traced (quality)**; quality is the grid's size, the steps and the temporal blend.

**Breakup.** `Fog::breakup` (0 for none, 1 for from nothing to twice as thick) multiplies the density by drifting noise (`Fog::breakup_at`: three octaves, as wide as a twenty-fifth of the range, mean 1) so the air has clouds of thick and thin. Only the froxel tier follows it: the grid's extinction and scattering, and the lamp haloes at the nearest point of each ray. The closed-form tier and the glass (`analytic_air`) and the path tracer go by the height alone, which has exact integrals, and the noise has none; to have the path tracer show it too it would need delta or ratio tracking (listed above). It averages out to the same air, so the Haze still means what it did.

**Glass.** The air is put over the picture before the glass is drawn over it, so a pane has the air between the eye and itself to take (in closed form, `analytic_air`, whichever tier ran: the glass shader has no room to bind the grid, and a pane is near): its own light (reflections, highlights) is taken by it as the picture's is, and what is behind the pane has only the part past it, so the part before is taken off what the picture shows there (the pane doesn't let it through) and put on once.

Things to settle: sky pixels use the atmosphere's own haze; only the 24 brightest lamps have shadow maps, so the rest get unshadowed halos (in the froxel tier every lamp has its halo, shadowed or not).

## Order

1. Path tracer: homogeneous and height fog, delta-free single scattering with next event estimation. **Done**, with the world's `Haze`.
2. Path tracer: equiangular sampling for lamps; the glow taken by the air.
3. Real-time `Fog` tier (analytic). **Done.**
4. Real-time froxel: sun and lamps by shadow maps (or rays, as the Shadows setting finds them), ambient from the probes. **Done**, without the sky halo in the ambient. Each frame injects a different sample of every froxel (a Halton sequence shifted per froxel), which a history grid, looked up from where it was by the last frame's camera, averages (0.1 of the new while the camera is still, 0.25 moving, 0.6 when the sun moves).
5. Real-time ray traced visibility in the froxel, once the shared denoiser exists.
