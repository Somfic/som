# The toon renderer

*A cartoon or anime style of the real-time renderer (`libs/rndr/toon`). `SOM_STYLE=toon` draws the Sponza example and the level in it; `toon::passes(gpu, toon::Style::default())` is the pipeline.*

## How it is built

A toon frame is a **pipeline of its own over the real-time renderer's `Frame`**, not a copy of the renderer and not a technique of one of its slots. Slots are alternatives that make the same thing, so what follows doesn't care which
ran; toon changes the shape of the pipeline (no light that adds up from the lights and everywhere else, no glass, no air, no film curve, and a stage for lines). So `toon::passes` puts the stages together again:

| Stage | Where it is from |
|---|---|
| setup, prepass, G-buffer, shadow maps | the real-time renderer's own (`renderer::setup_stage` and the others, made `pub` for it): nothing in them is about the style, and a figure's skin, a mask, a skinned character all work as they do there |
| shade (`toon/shade.som`) | toon's: each pixel lit from the G-buffer, the shadow maps and the lights, in bands |
| outline (`toon/outline.som`) | toon's: ink lines from the G-buffer's edges |
| antialiasing | `post`'s (`post::FxaaAntialias` and the others), which every renderer uses: written once against `post::Target` |
| inspect, present | the real-time renderer's |

The whole of a scene is drawn this way, not figures alone: the floor, the walls and the sky are lit by the same bands.

## Choosing it, and swapping while it runs

`tria::Renderers` holds the pipelines: the real-time renderer's, made when the program starts, and the toon one, made the first time it is picked (a pipeline that is never used costs nothing). The F1 screen's Graphics card has a
**Renderer** row (`Dev::renderer`), and the game loop tells `Renderers::pick` by it once a frame, so a swap takes effect on the next frame; the scene, the camera and the settings stay as they were. `SOM_STYLE=toon` starts in toon, and
`SOM_SWAP=30` swaps once at frame 30, to try it without the mouse. The level and the Sponza example both have it.

What a swap must not leave behind: a flat picture (`Output::flat`, set each frame by the toon shade pass and cleared by the setup) is shown with no film curve and by an exposure of 1 (`Output::fixed`), without changing the setting or
the exposure the real-time renderer has adapted to. The exposure doesn't adapt while toon draws, so it settles again after a swap back.

## What a pixel is

`shade.som`: the colour of what it is made of (`Params::diffused`, so a solid that scatters light is the colour it scatters to), in the band the lights put it in. Each light's share is `ramp(cosine of the angle to it, less what its shadow takes)`
(`Style::bands` of them, the first step at `threshold`, each as soft as `softness`), as strong as the light is against the sun's. Shade is the colour times `Style::shade` (a cool tint, as a painted shadow has), light is the colour
in the light's hue. On top: a blob of highlight (the lobe's edge, hard, on what is smooth) and a rim on the lit side where the surface turns from the eye. The bands see `Style::bump` of the normal map, not all of it, or a floor in low
light flickers from band to band. The sky is the sky.

`outline.som`: a pixel is a line if a neighbour `line_width` pixels away is in front of its surface and off the plane it is in (by `depth_edge` of how far away it is, so a floor going to the horizon isn't a line), is a
different part in front of it, or is a crease (the normals turn by more than `crease`). A line is on the far side of a silhouette, so it is round what it is the edge of.

A toon picture is what a screen shows, so there is no exposure that follows how bright it is (the pipeline has no `Expose`) and the shade pass sets the film curve to `Tonemap::Off`.

## Not done yet

- **Styles per material.** `Style` is one for the whole picture. What each material wants (its ramp, a shadow tint, a line colour and width, a rim, whether it has a highlight: skin has none, hair a ring) is a table by part, built like
  `Frame::materials` is, with a figure's parts counting on from `Frame::character_bases`; filled by mesh name, as `give_skin` is. Anime's own things (a face's shadow-threshold map, hair highlights, the eyes in layers) are that table's.
- **The style in the inspector.** `Style` is given to `passes` and the passes keep it. Settings belong in `Frame` (or in the toon frame) where the F1 screen can change them.
- **Lines by an inverted hull** (a second draw of each mesh, scaled out along its normals, back faces only) for lines of a width that follows the surface; the screen-space lines are the cheap choice and have none.
- **Bloom, a colour grade, a halftone or hatching**: in `post`, so any renderer has them.
- **The film curve** is forced off by the shade pass, whatever the setting says; the setting should be the style's.
- **Ambient light** is none: shade is a flat tint, and the sky's light on a surface isn't read. A sky-coloured shade would match the time of day.
