# Graphics settings: techniques to add

*Plan. The real-time renderer's settings (`libs/rndr/realtime/settings.som`) give each part of the picture a
technique, picked at run time, each running only when picked; a technique that comes in more than one cost
holds a `Quality`. The Sponza inspector shows them in its Graphics group, a technique and its quality in one
row (`cui_prop_enum_pair_ex`). This is what is missing, in the order to do it.*

## What there is

| Setting | Techniques | Quality |
|---|---|---|
| Ambient occlusion | material maps, GTAO, ray traced | GTAO (and its strength) |
| Global illumination | sky, light probes, screen probes, ray traced, off | none |
| Reflections | sky, ray traced, screen space, off | sky, screen space |
| Shadows | shadow map, cascaded shadow map (the default), ray traced, off | shadow map; cascades (quality, softness) |
| Volumetrics | off, fog, froxel | froxel (the grid's size) |
| Direct lighting | deferred, forward | none |
| Anti-aliasing | temporal, FXAA, off | none |
| Resolution | 100%, 75%, 50% | none |
| Prepass | off, on | none |
| Glass | screen space, ray traced, off | ray traced (dispersion) |

Not settings yet: the `expose` pass, the only post-processing (item 6). The "Shadow map" checkbox in the panel
only shows the sun's map; the setting is the Shadows row.

## 1. Shadows: a new row (done)

The jagged edge of the sun's shadow on the floor is the shadow map's resolution. A setting for it:

- **Shadow map**, with a quality: resolution and filtering (PCF, or PCSS for soft penumbrae).
- **Ray traced**: the BVH walk everywhere, hardware ray queries behind `@if GPU_SUPPORTS_RAY_QUERIES`. Soft
  contact shadows, no resolution to run out of. A small pass, since the rays already exist for reflections.
- **Off**.

The lamp shadows (`local.som`: 24 layers of 1024 by 1024 shared) go on the same row, traced the same way.
Contact shadows (a short screen-space march) for small detail are a possible extra under the shadow map.

## 2. Reflections: screen space (done)

A cheap technique between Sky and Ray traced. It is the usual way to get the room into a reflection (the
gold trim of Sponza's curtains, the floor in a metal) without a ray a pixel. Where its march finds nothing it
falls back to Sky, which already has the probe-based room fallback (`ROOM_KEEPS` in `environment.som`).

## 3. Anti-aliasing: a single-frame filter, and a render scale (done: FXAA and a resolution row; temporal upscaling is not)

- **FXAA or SMAA**: needs no history, so it works while the camera moves, where temporal smears.
- **Render scale**, with temporal upscaling: the easiest way to buy back frame time for the ray-traced
  techniques, and a natural `Quality` on the temporal one.

## 4. Quality on the ray-traced techniques

Ray-traced reflections, AO and GI have none. A split that fits: rays a pixel (or a probe), the roughness
cutoff for what is traced (`REFLECT_ROUGHEST`), and tracing at half the size. They would use the same paired
row as GTAO and the sky reflections.

## 5. Glass: ray traced (done, with dispersion as its quality: none, red-green-blue, six colours)

Next to screen space and off: refraction by rays, which sees what screen space can't (what is off screen or
behind other glass). It matches the other ray-traced techniques.

## 6. Post-processing: new rows, not alternatives

- **Tone mapping**: which film curve `expose` uses (today one).
- **Bloom**.
- **Volumetric light**: the sun through the colonnade, for the atmosphere sky. A bigger piece than the rest.

## 7. Direct lighting: tiled or clustered

Only worth it where there are many lights: Bistro's night lights. Deferred and forward are fine for Sponza.

## Left alone

**Ambient occlusion** has the useful ground covered (material maps, GTAO, ray traced); HBAO would duplicate
GTAO.

## Order

Shadows first (the most visible, and the most existing code to reuse), then screen-space reflections, the
anti-aliasing filter and render scale, quality on the ray-traced techniques, ray-traced glass, post, and
tiled lights if Bistro asks for them.

## 8. One denoiser for the ray traced signals

The ray traced techniques make noisy samples (shadows 4 rays a pixel and no denoising, reflections 1, glass a few) and each does its own
temporal averaging and blur (`Accumulator`), or none. Not one texture for all of them: visibility (shadows, AO), diffuse light and specular
light are different signals (history lengths, what an edge is, a reflection's reprojection by where its ray hit), and one filter over a
mixed image would smear one into another. One *denoiser*, though: a stage after each slot's image (`occlusion`, `diffuse`, `specular`, and
a new one for the sun's and the lamps' shadows), with a variance-guided edge-aware filter (SVGF: a few à-trous steps, stopped by normal, depth,
roughness and brightness) and the temporal history, set per signal. A technique then only writes raw samples. First for the ray traced
shadows (which have none), the ray traced reflections, and the glass's dispersion.
