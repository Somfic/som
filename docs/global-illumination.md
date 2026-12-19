# Global illumination for the real-time renderer

*Plan and status. The real-time renderer (`packages/rndr/realtime`) lights a pixel with the sun, point and spot
lights, and a flat sky ambient: a surface facing up gets the sky's colour, one facing down the ground's,
times its occlusion. Everything below replaces or adds to that ambient, and the path tracer
(`packages/rndr/reallife`) is the reference each is compared with.*

## What constrains the choice

- **Ray queries only work on the RTX machine.** The M1 has no ray-tracing hardware (the software walk is
  about 40 times slower), so anything that traces is behind `@if GPU_SUPPORTS_RAY_QUERIES`, with something
  that doesn't trace for the rest.
- **The web build has 16 textures to a shader.** The forward shader already binds 20 things (17 pictures,
  the materials, the lights and the shadow map), so what it reads must be few and packed: a cube, a handful
  of numbers, a probe volume as one texture.
- **The path tracer already renders the same scene**, with the same `pbr::Brdf`. Anything that can be
  baked from it, is, and each step is judged against it.
- **Light is HDR** (`RGBA16Float`, exposure and a film curve after), so an environment can be well over 1.

## How it is built: passes, and slots to plug techniques into

Every step below is a `pipeline::Pass` over a shared `realtime::Frame`, and where there is more than one way
to do a step, the ways are **alternatives in a slot**, one of them picked at run time. Nothing is wired to a
particular technique; a technique is wired to a *contract*, the image or texture it makes.

| Slot | Contract: what the pass makes | Alternatives (planned) |
|---|---|---|
| shadows | a `DepthMap` the sun's light is compared with, and one for the point and spot lights | one map (done), the lamps' maps (done), cascades |
| G-buffer | `Image<Surface>`: what each pixel sees | the rasteriser (done) |
| occlusion | `Image<Vec4>`, `x`: how much of the sky each pixel keeps, 0 to 1 | material maps only (done), ray traced (done), GTAO (done, the default) |
| indirect diffuse | `Image<Vec4>`: the light each pixel's matte part gets from everywhere else, already times what the surface keeps of it | sky (IBL, done), light probes (dynamic, done, the default), ray traced (a ray a pixel, done), screen probes (done), none (done); baked probes, lightmaps, reflective shadow maps |
| indirect specular | `Image<Vec4>`: the light its shine and coat get | sky (IBL, done), ray traced (done, the default), none (done); reflection probes, SSR |
| direct | `Image<Vec4>`: the lights' own light, shadowed, and what the surface gives out, its `w` how much of the pixel is drawn | deferred (done, the default), forward (done) |
| antialiasing | `Image<Vec4>`: the picture, its edges smoothed | temporal (done, the default), none (done) |
| combine | `Image<Vec4>` the display reads: direct + indirect diffuse + indirect specular, over the sky (the exposure reads direct + indirect diffuse alone, where something is drawn) | one |

What this buys:

- **Plug and play.** The indirect and occlusion passes read the G-buffer and write an image, as the path tracer's
  kernels do; a new technique is one more alternative in its slot, and the forward shader never changes (which
  also keeps it under the 20 things a shader can bind).
- **Comparison.** Each slot's image is a debug map (`packages/rndr/debug`), so what a technique made can be looked at
  alone; the panel has a select for each slot; and each pass reports its GPU time, so two alternatives are
  compared in milliseconds as well as by eye. A split view (alternative A on the left, B on the right) and a
  difference from the path tracer's picture are planned once there are two alternatives in a slot.
- **The cost** is the G-buffer pass in real time (about 2 ms on Sponza at 1280 by 720 with the whole model
  drawn twice), the price of techniques that don't care how the lights are drawn. A depth prepass for the
  forward pass to reuse is the first thing to look at if it matters.

A technique that has to be inside the forward shader (it wouldn't fit the contracts) is the exception, and is
said so here.

## The techniques, in the order they're done

| # | Technique | What it gives | Needs | Status |
|---|---|---|---|---|
| 1 | Image-based lighting (indirect) | Sky light on diffuse and shine, from an environment | a cube with mips (have), an HDR loader for real skies (not yet) | done; matches the path tracer on a metal sphere |
| 2 | Ambient occlusion | Corners dark; reflections not glowing in them | a depth and normal prepass, or ray queries | ray traced and GTAO done; shaded areas darker than the path tracer (no bounce) |
| 3 | Baked light probes | Bounce light, from the path tracer, for static scenes | probe grid, a bake pass, SH or octahedral storage | not done: dynamic probes (4) cover it |
| 4 | Dynamic probes (DDGI) | The same, updated each frame, feeding each other, with depth per probe | `reallife::arriving`; the software BVH walk where there are no ray queries | done |
| 4c | Screen probes (radiance, Lumen's final gather) | A probe on a surface for each 16 by 16 pixels, light kept by direction | the world probes of 4 to end its rays on | done |
| 4b | Ray traced diffuse | A bounce for each pixel, from one ray | the same, and the occlusion's accumulator | done |
| 5 | Lightmaps | The best look for static scenes | unique second UVs (read: `uv1`), a bake | |
| 6 | Reflection probes and SSR | Shine that shows the room | box-projected cubes, a depth prepass | |
| 7 | Reflective shadow maps | One bounce of the sun | colour and normal beside the shadow map | |

Not planned: voxel cone tracing and light propagation volumes (a lot of memory and tuning for what they
give), screen-space GI and radiance cascades (they need an HDR history and a denoiser first). Revisit when
the above is done.

### 1. Image-based lighting

What the sky does to a surface, without tracing it.

- **The environment** is a cube (`Gpu::cube`): its first level the sky as seen from the middle, drawn a
  face at a time (a `wgpu::Face` given to `Material::draw`). To begin with the sky is a function (a gradient, a horizon, a
  sun), the same one the path tracer will use for what a ray that escapes finds; a loaded HDR picture is
  another way to fill the same cube.
- **Diffuse** is the sky's irradiance, projected to 9 spherical-harmonic coefficients (SH2): a few `Vec3`s
  in a uniform, evaluated with the surface's normal, windowed against ringing (Ramamoorthi and Hanrahan).
- **Shine** is the cube prefiltered, a level for each roughness: each texel of level *k* the environment
  averaged over a GGX lobe of roughness *k / (levels - 1)*, importance sampled. A look-up in the shader at
  the reflection vector, at the level the surface's roughness says.
- **The split-sum** gives the rest: what the shine keeps of it is `f0 * A + f90 * B`, with `A` and `B` of
  the roughness and the angle to the eye (Karis' fit, no table to bind).
- **Occlusion** darkens both, and the shine's by how much of the lobe the surface hides (Lagarde's
  specular occlusion).
- Coat is a second look-up at the coat's roughness; sheen, iridescence, transmission and scatter keep what
  they have.

Judged by: a furnace test (a white rough sphere under a constant sky is that sky's colour all over) and the
path tracer's picture of the same scene under the same sky.

### 2. Ambient occlusion

Ray-traced where there are ray queries: a few short rays over the hemisphere per pixel, at half resolution,
filtered with the G-buffer's own edges. Screen-space (GTAO) elsewhere, from a depth and normal prepass.
Applied to the ambient light only, never to the sun. Judged against the path tracer with the sun off.

### 3. Baked light probes

A grid over the model's box (`Model::low`, `high`), a probe at each point holding the irradiance round it
as SH2, baked by the path tracer: from each probe, many paths, their light summed per direction. The forward
shader reads the eight probes round a point and blends them, weighted by direction so a probe behind a wall
doesn't leak. Stored in one 3D texture, or one 2D array, so it's a single binding. It lights what the
sky can't reach: the inside of a hall, under an arcade.

### 4. Dynamic probes

The same grid, each probe updated a few rays a frame with ray queries, the new light blended into the old
(hysteresis), plus a depth for each probe so a wall hides what's behind it (DDGI). Behind
`@if GPU_SUPPORTS_RAY_QUERIES`; without it the baked grid (3) is what's there. As built: see "Done so far".

### 4b. Ray traced diffuse

No grid: one cosine-weighted ray for each pixel, the light that comes back along it, averaged over frames and blurred over the
surface like the ray traced occlusion. Sharp where probes are soft, and the most it costs is in how many surfaces a ray follows.

### 5. Lightmaps

Baked like the probes, but on the surfaces: one texel of a second UV for each place a triangle is. Needs a
packing of the model's triangles into UV space where a file has none, which is most of the work.

### 6. Reflection probes and screen-space reflections

A cube at a point in a room, box-projected so a reflection moves right, for shine. Screen-space
reflections trace the depth buffer for what's on screen, and fall back to the probe where it isn't.

### 7. Reflective shadow maps

The sun's shadow pass also writes each surface's colour and normal; a pixel gathers the light of a sample of
those, as one bounce. Noisy, only the sun's, and mostly worth it in a scene with no probes.

## The sky is a source too

What a ray that escapes the model finds is a *sky*, made once (`scene::SkyMaker`) into a cube of light, a level for each
roughness, and the 9 numbers of its irradiance, and then looked up by every renderer: the path tracer's escaped rays and
sky pixels, and the real-time environment and background. Two ways to make one:

- **gradient**: the ground's colour up to the sky's, with the sun the scene says and always as warm.
- **atmosphere**: Hillaire's Earth (the constants `ssa` uses): single scattering by molecules and aerosols with ozone,
  marched per direction when the sky is made. The sun is where the time of day puts it (`Sky::sun_at`: it rises, climbs to
  the scene's noon sun, and sets half a turn round), and its light is what the air leaves of it, so a low sun is red and
  the sky goes mauve and orange with no one asking. Under the horizon, ground lit by sun and sky; at night, nearly black.

The panel has a sky select and, for an atmosphere, a time-of-day slider; `SOM_SKY=1 SOM_HOUR=18` does it without clicking.
A sky is remade only when its kind, the hour or the scene changes. Not here: clouds, a moon and stars, multiple
scattering (a gain stands in), aerial perspective on the model.

## Order of work and how each is checked

1. IBL, with a procedural sky; furnace test; compared with the path tracer under the same sky.
2. Ambient occlusion; compared with the path tracer, sun off.
3. Probes, baked; compared with the path tracer, and the bake time recorded here.
4. Dynamic probes; the same, and the cost per frame beside the shadow pass's.
5. Lightmaps, 6 reflection probes, 7 reflective shadow maps, as they turn out to be wanted.

A debug map for each (`packages/rndr/debug`): the irradiance as a picture, the occlusion, the probes drawn as
spheres, so what the light is made of can be seen.

## Done so far

- The passes and slots (above): `realtime::Frame` and its passes (prepare, shadow, raster, occlusion, indirect,
  direct, combine, expose, display), a select for each slot and the passes' times in the sponza panel, `SHOW_INDIRECT`
  and `SHOW_OCCLUSION` as maps. Alternatives so far: occlusion from the material maps, indirect from a flat sky (since split into diffuse and specular slots, below).
- `pbr::Brdf::environment`: what a surface does to light from everywhere (the split sum, Karis' fit, energy
  compensated, with a clear coat), tested as a furnace. The first thing the IBL alternative is made of.
- - Occlusion, two measured alternatives next to the model's own maps (`packages/rndr/realtime/occlusion.som`), all making `frame.occlusion`
  and all multiplied by the model's occlusion picture last. **Ray traced**: 16 cosine-weighted rays a pixel from the G-buffer
  against the model's triangles (unlimited range, so it is sky visibility, not just contact darkening), blurred over pixels
  of the same surface (distance from the surface's plane, not along it, so a surface seen at a slant still blurs): 4.4 ms on
  Sponza at 1280 by 720. **GTAO** (Jimenez et al.): 3 slices of 8 steps a side from the G-buffer's positions and normals alone,
  integrated analytically, the same blur: 3.9 ms, works everywhere, sees only what is on screen and near. They are
  alternatives, not layers: both estimate the same thing, and multiplying them would count every occluder twice. Seen: the
  ray traced map shows the hall's real shape (the floor mid grey, under the arcades black); GTAO only creases and contacts
  (the floor is white). Tested: the GTAO integral (open, shut, 45 degree walls). Not yet: temporal accumulation of the
  rays, a hybrid that takes GTAO's detail and the rays' reach. With occlusion measured, the shaded parts are darker than the
  path tracer's, since occlusion removes sky light and nothing puts the bounced sun back: what probes are for.
- Antialiasing as a slot (`packages/rndr/realtime/antialias.som`): **temporal** (the default) blends each frame with the one before's from where each
  surface was (`post::antialiased`, over `gpu::Reprojection`), and looks through a different place in each
  pixel each frame, moving or not (16 Halton points, `Random::halton` in std now; the history is looked up with the jitter taken in), so the edges come to be smooth; **none** is the
  picture as it is. It is what the G-buffer's one sample a pixel needs once direct light is deferred. 0.7 ms on Sponza at 1280 by 720.
  Seen: the sun's shadow edge on the floor stair-steps with none and is smooth with temporal; a turning camera shows no ghosts.
- Direct light as a slot of its own (`packages/rndr/realtime/direct.som`): **deferred** (the default)
  lights every pixel from the G-buffer with a kernel, so the model is drawn only the once, and **forward** draws the model lit into a
  4 sample target and resolves it. Both light a surface with the same function
  (`lit_by_lights`) and make `frame.direct`. On Sponza at 1280 by 720 the direct pass is 1.5 ms forward and 0.14 ms deferred, the
  frame 7.2 against 6.3 ms; the pictures look the same at that size, the difference being the G-buffer's one sample a pixel: deferred has
  no antialiasing of its own, which a temporal antialiasing slot (jitter, `post::antialiased`) would give both.
- Shadows of the point and spot lights (`packages/rndr/realtime/local.som`): one depth map of 24 layers of 1024 by 1024, a spot light taking a
  layer and a point light six (a cube, the side picked by the way a pixel is from the lamp), for the brightest lamps at the camera,
  drawn again only when the lamps chosen, where they are or the model change. The forward shader looks the layer up with the lamp
  in the same buffer (`Caster`: the light and where its shadow is). Tested: the faces' geometry (every way from a light is in
  the face it picks, the middle of each face is the middle of its layer, the depths run near to far). Seen in Sponza at night with
  `SOM_LAMPS=1` (a point light) and `2` (a spot): crisp shadows of the curtains and arcades. The limits are in `TODO.md`.
- Occlusion over time: the rays' seed changes each frame and what they find is averaged into a history carried across the camera's
  moves (`gpu::History`, `gpu::Reprojection::of`: the pixel itself where the camera hasn't moved, the pixels round where the
  surface was that are still it where it has, up to `AO_FRAMES` (10) frames, kept within what the samples round the pixel are so a light that changes isn't
  a ghost, and thrown away when a lamp or the sun does: `realtime::light_print`), so it needs only a 3 by 3 blur over its surface instead of 9 by 9,
  which had smeared texture detail and given edges steps. A pixel with no history sends `FRESH_RAYS` times the rays that frame. `gpu::Reprojection` (in std, over a small `gpu::Seen` trait that `gbuffer::Surface` implements) is the path tracer's own reprojection, taken out of it
  (it uses it now), and `SOM_SPIN=n` turns the camera by itself to see what happens as it moves.
- Skies as a source: gradient and atmosphere with a time of day, shared by the path tracer and real time (above). Tested: a
  noon sky is blue away from the sun, a low sun is red and a high one nearly white, no sun and a dark sky below the
  horizon, the sunset sky redder towards the sun, the sun's path, the harmonics against summing the sky for both.
Image-based lighting, as the second alternative of the indirect slot (`packages/rndr/realtime/environment.som`): the sky is
  a function (`sky`), drawn into a 128-pixel HDR cube, a level for each roughness (GGX importance sampled, 96
  directions a texel), and projected to SH2 for the matte part; the pass reads both per pixel from the G-buffer, with
  Lagarde's specular occlusion. 0.12 ms on Sponza at 1280 by 720. Tested: the harmonics against summing the sky, the
  cube's edges meeting, the split sum as a furnace. Seen: a metal sphere now reflects the sky where flat sky left it
  black. Compared with the path tracer on the metallic scene: the same sky (`scene::Sky::light`, in `packages/rndr/scene`, now what
  the path tracer's escaped rays and sky pixels find too), and the same reflection of it on a metal sphere; what real time
  lacks there is the other sphere in it. Without occlusion the shaded side of Sponza is too bright, as it would be with
  any sky.

- Global illumination, the indirect slot split in two: **diffuse** (`frame.diffuse`) and **specular** (`frame.specular`), added by the combine
  pass, so that what looks at the model replaces only the matte half; the sky's reflection stays the specular's. `realtime::Frame::ready_to_trace`
  puts the model's triangles, its materials and the frame's lamps (everything but the sun, which is the sky's) on the GPU once a frame
  for whichever pass asks (`Frame::rays`; the ray traced occlusion uses it too now). The light is found with
  `reallife::incoming(ray)`, which is the path tracer's own loop (`radiance`, split into the setup from a G-buffer pixel and
  `follow`, the path from a surface on) started at the first surface a ray meets: the sun and lamps with shadow rays, one more bounce
  by the material's `pbr::Brdf` lobes, emission, the sky when it escapes. A surface it meets is its material's average colour,
  not its picture. **Light probes** (`packages/rndr/realtime/probes.som`): a grid over the model (28 along the longest side, at most 8192),
  each probe 9 SH coefficients (`scene::Harmonics`, which the sky uses too, with new `dark`/`with_light`/`convolved`/`towards`),
  a quarter of them each frame sending 48 rays that cover the sphere (turned another way each frame), blended in by a quarter;
  a pixel takes the 8 round it, trilinear, weighted by whether it faces the probe, and zero if the surface's own way to the
  probe is blocked (what keeps light from leaking through walls). Sponza at 1280 by 720: update 2.4 ms, lookup 0.7 ms. **Ray traced**
  (`bounce.som`): 5.0 ms, 3 surfaces a ray 14.5 ms (so 2: the first lit, and one bounce more). Seen in Sponza (noon): both show the shaded
  arcades lit by bounce, warm from the floor, and the corners dark; the sky alternative lights them as brightly as the open. They
  are darker than the path tracer's 4 bounces; the probes smoother, the ray traced noisier and sharper. Tested: the grid's places, an
  even light is the same irradiance everywhere, light from above lights a floor and not a ceiling. Not yet: probes that bounce off
  each other (infinite bounces: a ray's surface reading the probes), depth per probe as in DDGI, a split view against the path tracer
  (dropped: switch with 1 and 2), the coloured material pictures in bounced light.

- Probes rewritten as DDGI (Majercik et al.), after they flickered: each probe keeps two 8 by 8 octahedral pictures in atlases (the light that comes
  to a surface facing each way, and the mean and mean of squares of how far a ray goes that way), found by `PROBE_RAYS` = 64 rays a probe
  (`reallife::arriving`, which returns the first surface's own light and what it keeps of light: the sun, lamps and emission, 1 surface)
  to which the ray adds what the probes already hold at the surface it met, times its colour, so a bounce is one ray and every bounce there is
  ends up in the grid in time. Averaged over frames (a share falling as 1/n to 3%; every probe every frame for the first 8; a quarter
  of them after; a moving sun takes the count back to 6). A pixel takes the 8 probes round it by trilinear weight, whether it faces them, and
  Chebyshev's bound on whether the depths let the probe see it, so no shadow rays and no leaking through walls. Sponza at 1280 by 720: update
  0.54 ms (the SH probes took 3.6), lookup 0.31 ms; the shaded arcades are brighter than with 2 bounces, and the frame to frame change is that of the sky
  alternative's (the antialiasing's), none of the probes'. The ball overlay (`ProbeOverlay`, the panel's Probes switch, `SOM_PROBES=1`) draws each
  probe in the light it holds. The cache is an irradiance cache: matte surfaces only. A radiance cache (the light unconvolved, per direction, to finish
  the rays of screen probes and to light glossy surfaces) is the next step. Tested: the octahedral mapping both ways, a step off a picture's edge,
  the rays covering the sphere, turned each frame.

- Screen probes (`packages/rndr/realtime/screen.som`), the radiance step: one probe on a surface for each 16 by 16 pixels (the middle pixel's, or the first of four others
  that isn't the sky), 8 by 8 rays over the hemisphere it faces (cosine weighted, each texel its own square of directions, turned a little each frame),
  and the light of each ray kept as it is, by direction, in an atlas; each ray is one bounce (`reallife::arriving`) with what the world probes hold added at the surface it meets, so all the
  bounces are in it. A pixel takes the 4 probes round it that are its own surface (bilinear, the way they face, how far off its plane) and finds the light that comes to its own
  normal (each ray's light times its cosine to that normal over its cosine to the probe's: the cosine weighted samples undone), so a bumpy surface gets what its bumps face; with no probe,
  the world probes' light. A probe's picture is averaged over frames from where its surface was in the frame before (`gpu::Reprojection::of`, the probes of the tiles it was in, if
  they are the same surface), so a moving camera keeps it: without that the tiles showed as blotches. Sponza at 1280 by 720: 4.6 ms with the world probes' 0.54, against 5.0
  for a ray a pixel. Error against the path tracer (RMSE of the same view, noon, the picture after the exposure): sky 0.166, world probes 0.091, ray traced 0.080, screen probes 0.082
  (these include the direct light's and the exposure's differences, so the order is what counts). Seen: smoother than the ray traced in motion. It flickered at first (0.0058 frame to frame, the antialiasing alone 0.0032), not from the rays' noise
  (a slower history changed nothing) but at the edges of things (curtains): a pixel whose 4 probes were the wrong surface changed from the probes' light to the world probes' as the
  jittered G-buffer moved an edge. Fixed by weights that fall smoothly with distance from the plane, a share of the world probes' light always taken in
  (`SCREEN_FALLBACK`), and, what took it to the antialiasing's own 0.0032, what each pixel gathers averaged over frames and blurred over its surface like `bounce.som`'s
  (`Accumulator`, a millisecond). Tested: the rays are unit, over the hemisphere, cosine weighted on average, and the tiles cover the picture. Not yet: importance sampling the rays by the
  light the frame before found, a spatial filter between probes, adaptive placement (a probe at every tile on a flat wall is more than it needs), the gather's cost (most of the time), glossy surfaces reading the probes' radiance.
- The occlusion slot now applies to every diffuse alternative: the ray traced and screen probes ones multiplied only the model's own occlusion picture before, so
  picking ray traced occlusion or GTAO changed nothing under them. They now multiply `frame.occlusion` (which has that picture in it) when the light is applied,
  and their accumulated light no longer takes the picture in twice (`Accumulator::resolve`'s `material` flag). With rays that find the sky's visibility themselves
  and an occlusion that measures it too, some of it is counted twice: the slot is for the detail the probes and a ray a pixel miss.

- Specular from the model (`packages/rndr/realtime/reflection.som`), the first of the next steps: **ray traced**, one ray a pixel in a way GGX's half vectors send light from (as likely as
  the roughness makes them; the mirror's way where one would go into the surface), the light that comes back along it from `reallife::arriving` plus what the world probes hold at the surface
  it meets (so the room's own light is in the reflection), the sky at its roughness's blur where it gets away; averaged over 8 frames at most (a reflection moves with the camera) and blurred over
  the surface (`Accumulator::resolve` now takes how many frames), and times the split sum's shine (`Brdf::environment`) and the occlusion slot's specular occlusion. A surface that is rough
  (over 0.55) and dull (shine under 0.08, a dielectric) isn't traced for and keeps the sky's reflection: it wouldn't show. The coat keeps the sky's. Seen on the metallic test scene: the
  metal sphere reflects the yellow one next to it, which the sky's reflection never could, as the path tracer's does (1.1 ms there); Sponza 1.4 ms at 1280 by 720. Tested: which surfaces are traced for.
  Not yet: the screen probes' radiance for rough surfaces (they could give a rough surface's blur for nothing: the rays are there), a hit surface's own reflection (it has the
  sky's only, through the world probes' irradiance: a mirror in a mirror is dark), textures at the hit.
- Adaptive screen probes (`screen.som`, rewritten): three levels of tiles, 16, 8 and 4 pixels, with 8 by 8, 4 by 4 and 2 by 2 rays. The first covers the picture; a tile of the next
  level has a probe only where the middle of it isn't enough covered by the probes before (`SCREEN_ENOUGH` of weight: the same surface, near, facing), found in two small passes
  (`place_probe`); a pixel takes the biggest tiles that cover it, else the most of them there was, with some of the world probes' light besides. Edges and thin things (the curtains' rims, a rail
  against a wall) get probes of their own. Weight for the way a probe faces is looser now (a cosine squared: the rays' cosine weights already give a pixel the light for its own
  normal), which is what let a curtain's folds be covered. Error against the path tracer 0.0798 (0.0817 before). Cost 5.5 ms on Sponza at 1280 by 720, after:
- The G-buffer of the frame before is `Frame::previous`, swapped with `surfaces` each frame by `Prepare` instead of copied by every pass that keeps something (the temporal antialiasing, each
  `Accumulator` and the screen probes each copied it, a fifth of a millisecond to nearly one each): the antialiasing now takes 0.23 ms against 0.68, the screen probes 4.6 against 10.
- Blur further where there is little history (`Accumulator`: a pixel that is the average of fewer than 5 frames is blurred 4 pixels round, not 1), and the screen probes' ray clamp is 4: both for the
  noise at what a walking camera uncovers. Not reproduced here (walking down Sponza's arcades at several speeds and times of day, with `SOM_WALK`, `SOM_TURN`, `SOM_SIDE`, which start and move the
  camera): it was seen in someone else's walk, and might have been an earlier version's.
- The sky's specular light showed everywhere: a rough surface's shine takes the sky reflected, which in an arcade or a vault is something else. With the diffuse light now measured it was a grey veil over
  everything shut in (a corridor's mean brightness 0.51 with it, 0.37 without). The world probes' depth pictures now keep, in `z`, what share of the rays that way got away (`ESCAPED_AT`), which says how open to
  the sky a probe is each way, and the specular light's sky is times how open the surface is the way its shine looks (`sky_open`: the reflection, bent towards the normal as the roughness spreads the lobe),
  for the sky's reflection and for the traced reflection's rough surfaces. With the fix, specular on is the same brightness as off in the corridor, and in the open hall. The world probes now run whenever
  there's a sky or traced specular (0.5 ms): `Frame::wants_world_probes`.
- Textured colour where a ray meets a surface (UVs in the ray hits). A hit used to be its material's average colour. `scene::Model` now keeps, for the ray tracer, a small picture of each material's colour
  (`albedos`, a texture array of `ALBEDO_SIZE` = 64 pixels square, linear light, tint in, drawn from the material's picture by the same pass-with-a-quad that makes the sky's cube) and the picture coordinates of
  each triangle's three corners with the picture's place already applied (`triangle_uvs`; `Material::layer` and `first` say where a part's are). `reallife::textured` takes the albedo of a hit from them (`Hit::blend` of
  the corners' coordinates, the picture repeating), and `radiance`, `follow`, `arriving` and `incoming` take a `Looks` for it: the path tracer's later bounces, the world probes' rays, the screen probes', the
  traced bounce and the reflection all see the texture of what they meet. Error of the screen probes against the path tracer (RMSE, the same view as before) 0.0634, from 0.0798 with average colours; the path tracer's own
  picture changed by 0.0076 (its first surface was always textured; its later bounces now are). Screen probes 5.8 ms, the world probes 0.74. Not yet: a picture's alpha (a cut-out is its average coverage still), metal and roughness
  pictures (a hit has the material's averages), vertex colours, a thumbnail's mip levels (64 pixels is what a ray sees however far the surface is).
- Light through the curtains with the light probes: the depth pictures (8 by 8 of a blurred mean distance) can't tell a curtain from nothing when some of a texel's rays pass beside it, so a probe in the sunlit
  courtyard lit the floor behind a hem. Where a surface is lit for the picture (the light probes' lookup, the screen probes' fallback, the specular's openness: `by_ray`) a ray from the surface to each probe now
  says whether something is between, as the first probes' lookup did, and a probe it finds blocked counts for `LOOSE_SHARE` (4%) of what it would, not nothing: with all of them blocked, a pixel at the edge of
  something took the sky's irradiance (a white rim round every curtain and arch), now it takes what the depths alone said. The probes' own rays (a bounce's light at the surface they meet) stay with the depths
  alone: a ray there is 64 a probe. 0.56 ms the light probes' lookup, as before. Error against the path tracer: light probes 0.076 (0.091 before this and the textured colours), screen probes 0.063.
  Seen once and not reproduced in some dozen runs since: "Texture ... is invalid" at the start of a run (a resize while it starts, perhaps: an image refit after something recorded using it).
- Colourful blobs where the camera uncovers a surface (strafing past a column along a corridor; reproduced with `SOM_STRAFE=-4 SOM_SIDE=-60 SOM_AHEAD=200`, 14 frames in): a probe on a newly seen wall has no history, so what a pixel
  took from it was its 64 rays alone, and the few that found a bright coloured thing made a blob the size of a probe, which smoothed out over the next frames. Two changes, both for a probe that has little to go by.
  A first level probe with no history sends `NEW_BURST` (4) rays a texel, each somewhere else in the texel, `YOUNG_BURST` (2) with fewer than 3 times found, and what it finds counts for as many rays as it sent;
  only the first level's, as the finer levels' probes come and go with where the coarse ones don't cover, and had a 30% of the picture paying four times for nothing. And the first level's atlas is shared
  with the probes round it (`filtered_probe`: the 8 neighbours that are the same surface, the same texel, each as much as its light has been found, to 8 times): a new probe takes what the old ones beside it
  say, an old one is hardly changed, an edge keeps its own. The histories keep what the probes found; the pixels gather from the shared atlas. Seen: the blobs on a vault are gone in the same view. Cost on Sponza: 5.3 ms
  before, 5.5 to 6 steady, 7 while a surface is uncovered. Not found: why a long walk down a corridor in the dark (what was reported first) showed none here; this change is for the uncovering. A finer
  level's probes appearing and disappearing as the coverage test flips with the jitter is still there: it would want a hysteresis on the placing.
- Found while looking: the occlusion slot is now applied to the diffuse light of the ray traced, screen probes and light probes, and ray traced occlusion measures the sky a surface sees, which in a corridor
  is none: with it picked, the corridor is black. GTAO and the model's own maps are fine. It wants a decision (apply the slot to the light of the sky only, which the probes can't split).
- The same fix for the light probes, as far as it fits: world probes are fixed in the world, so nothing is ever uncovered, and what they have in common with a new screen probe is a new model or sky, or a sun that has
  moved (then their count is taken back to 6, so a few samples). Those now have every probe looked at each frame for the first 8 (as a new model already had), not a quarter of them, so the light follows the sun without
  noise (0.5 ms to 2 while it moves). Not done, on purpose: sharing a probe's light with the probes beside it, as the screen probes do. Screen probes beside each other are known to be one surface; world probes
  are on a grid through walls, and sharing across a wall is the leak the depth pictures and a ray to each probe exist to stop.

### Light probe tuning log (2026-12-06)

One benchmark, three views (Sponza from the atrium end, Sponza under the arcade, the Bistro), light probes picked, 300 frames, an RTX 5070 Ti at 1280 by 720; "update" and "lookup" are the probes' two passes in ms, "RMSE" the picture's difference from the path tracer's of the same view (400 frames), lower is closer. Timings vary by about 0.05 ms between runs; the differences in RMSE under about 0.003 are noise (where the grid falls on the walls matters as much as how many probes there are).

| step | view | probes | update ms | lookup ms | frame ms | RMSE vs PT |
|---|---|---|---|---|---|---|
| baseline | hall | 6786 | 0.57 | 0.56 | 5.11 | 0.0743 |
| baseline | arcade | 6786 | 0.57 | 0.58 | 5.00 | 0.1374 |
| baseline | bistro | 4704 | 0.42 | 0.69 | 7.67 | 0.1204 |
| 1 cull+relocate | hall | 6786 | 0.57 | 0.67 | 5.01 | 0.0752 |
| 1 cull+relocate | arcade | 6786 | 0.58 | 0.57 | 5.05 | 0.1403 |
| 1 cull+relocate | bistro | 4704 | 0.44 | 0.66 | 7.58 | 0.1206 |
| 1a cull only | hall | 6786 | 0.57 | 0.55 | 5.05 | 0.0755 |
| 1a cull only | arcade | 6786 | 0.58 | 0.58 | 5.06 | 0.1377 |
| 1a cull only | bistro | 4704 | 0.44 | 0.67 | 7.71 | 0.1206 |
| 2 density 18 along | hall | 2052 | 0.24 | 0.54 | 5.00 | 0.0863 |
| 2 density 18 along | arcade | 2052 | 0.24 | 0.58 | 4.93 | 0.1296 |
| 2 density 18 along | bistro | 1596 | 0.20 | 0.70 | 7.64 | 0.1215 |
| 2 density 40 along | hall | 13616 | 1.09 | 0.63 | 5.38 | 0.0763 |
| 2 density 40 along | arcade | 13616 | 1.10 | 0.68 | 5.39 | 0.1343 |
| 2 density 40 along | bistro | 13530 | 1.10 | 0.71 | 8.38 | 0.1155 |
| 2 density 22 along | hall | 3220 | 0.29 | 0.56 | 5.05 | 0.0931 |
| 2 density 22 along | arcade | 3220 | 0.29 | 0.57 | 4.95 | 0.1192 |
| 2 density 22 along | bistro | 2737 | 0.27 | 0.69 | 7.64 | 0.1205 |
| 3a rays only if along>=0.1 | hall | 6786 | 0.57 | 0.40 | 4.97 | 0.0758 |
| 3a rays only if along>=0.1 | arcade | 6786 | 0.57 | 0.39 | 4.93 | 0.1382 |
| 3a rays only if along>=0.1 | bistro | 4704 | 0.42 | 0.43 | 7.14 | 0.1293 |
| 3a rays only if along>=0.2 | hall | 6786 | 0.57 | 0.37 | 4.98 | 0.0780 |
| 3a rays only if along>=0.2 | arcade | 6786 | 0.57 | 0.37 | 4.91 | 0.1383 |
| 3a rays only if along>=0.2 | bistro | 4704 | 0.41 | 0.37 | 7.07 | 0.1357 |
| 3a rays only if along>=0.05 | hall | 6786 | 0.57 | 0.57 | 5.01 | 0.0750 |
| 3a rays only if along>=0.05 | arcade | 6786 | 0.57 | 0.43 | 5.00 | 0.1374 |
| 3a rays only if along>=0.05 | bistro | 4704 | 0.43 | 0.51 | 7.35 | 0.1227 |

What the steps showed:

- **1. Moving probes off walls and not tracing the ones inside solids**: nothing. About a tenth of Sponza's probes are inside walls (drawn red by the overlay in the experiment), and not tracing them did not change the update's 0.57 ms: the update is mostly fixed
  cost of the passes over the atlases, not rays. Moving the others off the surfaces (0.2 of a spacing) made the arcade view a little worse (0.137 to 0.140) and nothing else better. Reverted.
- **2. Density**: the cost of the update goes with the count (0.24 ms for 2,052 probes, 0.57 for 6,786, 1.09 for 13,616) and the lookup does not, but the picture hardly does either: the arcade and the Bistro are as close with a third of the
  probes (0.130 and 0.122 against 0.137 and 0.120), the hall is closest at the default (0.074; 0.086 with 18 along, 0.093 with 22, 0.076 with 40, which isn't in order: where the grid falls on the walls matters as much as how many there are). So fewer probes (18 to 22 along) saves 0.3 ms and
  costs some of the hall; uneven density was not tried, since the count itself isn't what limits the picture. Left at 28.
- **3. The lookup**: a ray to each of the 8 probes a pixel takes was a third of the lookup's cost. Casting it only to probes whose weight by nearness is at least 0.05 (`RAY_ALONG`) keeps the picture where it was and saves 0.1 to 0.2 ms
  (0.1 saves more, 0.16 ms, and the Bistro's error goes from 0.120 to 0.129; 0.2 from 0.120 to 0.136). Kept at 0.05.
