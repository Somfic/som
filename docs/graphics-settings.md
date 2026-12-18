# Graphics settings: techniques to add

*Plan. The real-time renderer's settings (`packages/rndr/realtime/settings.som`) give each part of the picture a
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
| Subsurface scattering | off, translucency, screen space, ray traced | screen space (places a pixel), ray traced (rays a pixel) |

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

- **Tone mapping**: which film curve `expose` uses (`post::Tonemap`: GT7, the default, AgX, ACES, Reinhard or off).
- **Bloom**.
- **Volumetric light**: the sun through the colonnade, for the atmosphere sky. A bigger piece than the rest.

## 7. Direct lighting: tiled or clustered

Only worth it where there are many lights: Bistro's night lights. Deferred and forward are fine for Sponza.

## 9. Subsurface scattering (done)

Light that goes in under a surface and comes out somewhere else: skin, wax, marble, fruit, leaves. A row of its own (`Subsurface`, `realtime/subsurface/`), a stage between the direct light and the composite that runs
only when the model has a material that scatters (`pbr::Params::scattering`). Each technique makes the same thing, `frame.output.subsurface`, the change to the direct light that `Combine` adds.

A material opts in with what glTF already says, not a parameter of the engine's own:

- **A solid that scatters** (`KHR_materials_scatter` with a `KHR_materials_volume` that has an `attenuationDistance` and, for a transmission, a `thicknessFactor`): the colour it scatters to
  (`multiscatterColorFactor`) is the albedo of the profile, and `attenuationColor` over `attenuationDistance` is the mean free path of each colour (red goes furthest in skin). It is drawn as a solid in the G-buffer, matte in
  the colour that scatters out of it (`Params::diffused`) if it has a transmission, as a glTF skull does, and in its own colour if it has none (skin, whose picture is its colour, which the scattering only blurs); with a
  transmission it used to be glass, left out of the G-buffer and shown over the picture. The Khronos `ScatteringSkull` is one.
- **A thin part that lets light through** (`KHR_materials_diffuse_transmission`): a share of what the surface doesn't reflect goes through its back, in a colour, by a picture of how much (its alpha, in the top byte of
  the G-buffer's `first.w`). The Khronos `MandarinOrange` is one. The path tracer leaves it out.

The techniques:

- **Translucency**: no pass. As the lights light a surface (`direct::lit_by_lights`), a light behind it gives what diffuse transmission lets through its back: the cosine on the back, times the colour and what the
  thickness leaves of it (`Scattering::lit_through`). The shadow is looked up where the light would come out of the solid, as far as it is thick. A thin shell with no thickness has none, since the shadow of the rest of what it
  is part of would take all of it, so light gets through whatever is between it and the light: the price.
- **Screen space**: the lights' matte light (`direct::matte_light`, found as the direct pass found it) is gathered over the surface by Burley's normalized diffusion profile of each colour, a few places a pixel picked by
  the profile's own odds, each of the three colours' profiles in turn (Golubev 2018). The pixel's change is what the places round it give, less what it has. A place that isn't of something that scatters gives the pixel's own.
  Smoothed over the places of the same surface and averaged over the frames. It is cheap and blind to the shape of what is behind: a thin part doesn't glow, which is why it has Translucency's term too.
- **Ray traced**: after Zhang and d'Eon (SIGGRAPH 2025). The light that goes in is found by a ray through the solid to where it comes out (the light of the lights there, less what the medium takes on the way), and by a second
  ray from a place picked along the way (what is scattered once). The blur is only the light scattered more than once: the profile less its first order in the albedo. It sees the shape: light through the thin parts of the skull,
  a darker thick one. It needs the model's triangles traced (hardware ray queries, to be fast), and a few rays a pixel, as `Quality` says.

**Human skin** is a preset, not hand-tuned attenuation numbers: `model::Skin::human()` (the distances of Jensen et al. widened for the layers, red 8 mm, green 3.2, blue 2; most of the matte light scattered; a profile a fifth
wider; an ear's thickness) and `Model::give_skin(mesh name, skin)`, which sets a mesh's material to it. `tria::give_skin` does it for Dante's head and bare upper body, when the level loads him and when a figure is cast. Two things in
the blur are for skin. The profile has a **tail**, a second profile `pbr::TAIL_SPREAD` (3) times as wide that a share of the light goes by (`Params::scatter_tail`, not in glTF), since skin's light goes both near and far. And the
matte light is divided by the **square root of its colour** before the blur and multiplied by it after (`root_of`), so the colour bleeds as light does and what is painted on the face (pores, freckles, veins) isn't washed out with
it. The level's `SOM_ARM` and `SOM_PIVOT` (centimetres) put the camera close to the face.

A character's meshes have materials of their own now (`Character::materials`): `Frame::materials` is the model's and then each character's, and a character's meshes' parts count on from where `Frame::character_bases` says
(`SkinnedDraw::part_base`), where they all shared the model's first before, so what the lights read of a figure's skin was the level's first material.

The light from everywhere else is scattered with the lights' (`frame.indirect.diffuse`: whichever of the sky, light probes, screen probes or ray traced bounces makes it, already times what the surface keeps of it and
its occlusion). Its change is added to the matte image the blur reads, so the pinches of occlusion in a crease (the eye sockets, the nostrils) are filled in, as they are in skin, and what a noisy GI makes is blurred. In the
ray traced technique the rays find only the lights' light, so this light has a blur of its own by the whole profile (`indirect_at`), and the multiple-scattering blur has the lights'.

What is left out: the lights' shine and the glow aren't scattered. The path tracer has no diffuse transmission, and has a scattering solid as glass to
refract into, so it isn't the ground truth for any of these. The profile is Burley's, which a layered material (skin's own layers) isn't. `SOM_SUBSURFACE` (`1` translucency, `2` screen space, `3` rays) and
`SOM_SUBSURFACE_QUALITY` pick the technique in the Sponza example, whose Subsurface scenes (`download.sh samples`) are the skull and the orange; `SOM_AMBIENT` takes down the sky's light to see them by the lights alone.

## 10. Post-processing: bloom and colour grading (done)

All of the post-processing is one `post::Settings` (`GraphicsSettings::post`): the antialiasing, the film curve, the bloom and the grade. A renderer tells the passes by it through `post::Target::settings`, so the real-time and the toon
renderer have the same ones, and the F1 screen has them as the options of the post stage (the Performance panel).

- **Bloom** (`post/bloom.som`, a pass before the antialiasing; `Bloom::default()` is off, intensity 0, which leaves the picture as it was). It reads the picture as linear light, as it is drawn, **times the exposure**, and keeps what is brighter than
  `threshold` (1 is as bright as a screen goes, before the film curve) with a soft `knee`, by the brightest colour, so it follows the auto-exposure as an eye does. What glows is capped (`MOST_GLOW`, so a sun's disc or a hot highlight can't
  drown the picture), blurred through a chain of 6 pictures each half the size of the one before, and added back in linear light, which the film curve then eases. `scatter` is how much of each blurrier picture is added to the one above (how far
  it reaches). The blur is a setting that can be changed while it runs (`Bloom::blur`): **dual Kawase** (the default: 5 places down and 8 up, the cheaper) or **Gaussian** (the same chain with each picture blurred across and down by a 9 place
  Gaussian: smoother and wider, two more passes for each picture; 0.19 ms against 0.11 on Sponza at 1280 by 1290).
- **Grade** (`post/grade.som`) is done as the picture is shown (`finish_graded`, which is `finish_at` with a `Grade`), so it costs the pixels nothing more and a renderer that shows light with it has it. An exposure bias in stops and a white balance
  (temperature, tint) go before the film curve; the contrast about the middle grey, the saturation and a vignette go after it, on what a screen shows. `Grade::default()` changes nothing.
- `SOM_BLOOM`, `SOM_BLOOM_THRESHOLD`, `SOM_BLOOM_SCATTER` and `SOM_BLOOM_BLUR` (`0` dual Kawase, `1` Gaussian), and `SOM_EXPOSURE_BIAS`, `SOM_TEMPERATURE`, `SOM_TINT`, `SOM_CONTRAST`, `SOM_SATURATION` and `SOM_VIGNETTE`, all in
  hundredths, set them to start with in the level and the Sponza example.

Not done: the bloom is the pictures' one for all, with no lens dirt or star; the grade has no lift, gamma and gain or curves, and no LUT; a vignette is round and not by the lens.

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
