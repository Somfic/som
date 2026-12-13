# The toon renderer

*A cartoon or anime style of the real-time renderer (`packages/rndr/toon`). `SOM_STYLE=toon` draws the Sponza example and the level in it; `toon::passes(gpu, &toon::default_looks())` is the pipeline, and `Frame::toon` (`realtime::ToonStyle`) is how it looks as a whole.*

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

## Looks by kind of material

A material has a **kind** (`model::Material::kind`, which `scene::Material` carries to the renderer): `KIND_DEFAULT`, `KIND_SKIN`, `KIND_HAIR`, `KIND_CLOTH`, `KIND_METAL`, `KIND_EYES`, `model::KINDS` in all. A program says it by mesh name
(`Model::give_kind(mesh, kind)`; `give_skin` makes skin, and `tria::give_skin` does Dante's skin, eyes and clothes). The kind travels with the materials in `Frame::materials`, which a character's meshes are in, so it works for figures as
for the level. The scene layer only carries a number: what it means is each renderer's.

The toon renderer has a `Look` for each kind (`toon::default_looks()`, given to `toon::passes`, on the GPU in a buffer): the colour its **shade** is of (skin's is warm and red, a cloth's cool), how much **highlight** and **rim** it has (skin none, metal
a hard one), and its **line**: colour (skin's is brown, not black) and width in pixels (0 for none: eyes). `realtime::ToonStyle` (`Frame::toon`) is what is the same over the whole picture (the bands, the edges' sensitivity). A line is its owner's: the ink round a figure against the
floor is the figure's and not the floor's, though it is drawn on the floor.

## Choosing it, and swapping while it runs

`tria::Renderers` holds the pipelines: the real-time renderer's, made when the program starts, and the toon one, made the first time it is picked (a pipeline that is never used costs nothing). The F1 screen's Graphics card has a
**Renderer** row (`Dev::renderer`), and the game loop tells `Renderers::pick` by it once a frame, so a swap takes effect on the next frame; the scene, the camera and the settings stay as they were. `SOM_STYLE=toon` starts in toon, and
`SOM_SWAP=30` swaps once at frame 30, to try it without the mouse. The level and the Sponza example both have it.

What a swap must not leave behind: a flat picture (`Output::flat`, set each frame by the toon shade pass and cleared by the setup) is shown with no film curve and by an exposure of 1 (`Output::fixed`), without changing the setting or
the exposure the real-time renderer has adapted to. The exposure doesn't adapt while toon draws, so it settles again after a swap back.

## What a pixel is

`shade.som`: the colour of what it is made of (`Params::diffused`, so a solid that scatters light is the colour it scatters to), in the band the lights put it in. Each light's share is `ramp(cosine of the angle to it, less what its shadow takes)`
(`ToonStyle::bands` of them, the first step at `threshold`, each as soft as `softness`), as strong as the light is against the sun's. Shade is the colour times the look's shade (a cool tint, as a painted shadow has), light is the colour
in the light's hue. On top: a blob of highlight (the lobe's edge, hard, on what is smooth) and a rim on the lit side where the surface turns from the eye. The bands see `ToonStyle::bump` of the normal map, not all of it, or a floor in low
light flickers from band to band. The sky is the sky.

`outline.som`: a pixel is a line if a neighbour `line_width` pixels away is in front of its surface and off the plane it is in (by `depth_edge` of how far away it is, so a floor going to the horizon isn't a line), is a
different part in front of it, or is a crease (the normals turn by more than `crease`). A line is on the far side of a silhouette, so it is round what it is the edge of.

A toon picture is what a screen shows, so there is no exposure that follows how bright it is (the pipeline has no `Expose`) and the shade pass sets the film curve to `Tonemap::Off`.

## Not done yet

- **Anime's own things**: a face's shadow-threshold map, hair highlights (a ring), the eyes in layers. These are per pixel, so they are pictures a material has, not a kind; the kinds (above) are what is the same over a whole material.
- **A kind by picture** is done (below): a material may have a map of which of up to four kinds each of its pixels is. Dante's hair did not need it in the end (it is cards of its own, `t_dante_DT_white_dm`, which are given `KIND_HAIR`), but lips, brows and irises that share a face's picture do.
- **Lines by an inverted hull** (a second draw of each mesh, scaled out along its normals, back faces only) for lines of a width that follows the surface; the screen-space lines are the cheap choice and have none.
- **Bloom, a colour grade, a halftone or hatching**: in `post`, so any renderer has them.
- **The film curve** is forced off by the shade pass, whatever the setting says; the setting should be the style's.

## A kind by picture

A kind is a material's, but a material can say that some of its pixels are another kind: `Model::give_kind_map(mesh, picture, [a, b, c])` gives the materials of the meshes named a grey picture where its red is 0 for the material's own kind and 85, 170 and 255 for `a`, `b` and `c`. What the renderer is given (`scene::Material::kind`) is the four kinds a byte each (`Material::packed_kind`), and a pixel's pick is two bits (`Surface::variant`, `Surface::kind_of`).

What it costs, which is nothing to the renderers that don't want it:

- **No extra G-buffer**: the two bits are the top of the colour word, which its three tens of bits leave. A pixel's kind is then one shift of a word the shade pass has already read.
- **The picture is only looked up when the frame asks** (`View::kinds`, from `GBuffer::kinds`, which only the toon renderer sets, in a stage of its own before the G-buffer pass), and only by a material that has a map (`Skin::kind_mapped`), so the real-time renderer's draws are the same as they were, and a toon material with no map costs a branch that every pixel of it takes the same way.
- **One extra texture read per pixel of a mapped material**, one channel, the nearest (a kind is not blended), at the material's own picture size: a 1-channel or small picture is enough.
- **The outline reads the kind of its neighbours from the G-buffer** the same way, not by fetching their materials again for each, so lines are as they were.

The picture is a data picture, read as it is (no sRGB); any picture the loader reads will do, a grey one too. Its places are the material's UVs, so draw it over the layout of the texture it is for (a face's is not the whole of its picture: a map that is black over the face's part of it is its own kind there), and `give_kind_map` is 0 if the picture can't be read. `SOM_KIND_MAP=file.png` in the level gives one to Dante's head, to try it.

## The style, live

The style is the frame's (`Frame::toon`, a `realtime::ToonStyle`), read by the passes each frame, so it can be changed while the picture is drawn: the "toon" stage of the F1 screen's Performance panel has a slider for each of the bands, where and how softly they step, how much of the normal map they see, how much the shade follows the sky, and when the lines are drawn, and a button to reset them. It is not in `GraphicsSettings`, so changing it doesn't take a quality preset's name away. `SOM_TOON_BANDS`, and in hundredths `SOM_TOON_THRESHOLD`, `SOM_TOON_SOFTNESS`, `SOM_TOON_BUMP`, `SOM_TOON_AMBIENT`, `SOM_TOON_DEPTH_EDGE` and `SOM_TOON_CREASE`, set it from the environment, to try it without the mouse.

## Ambient: shade that follows the sky

What is in shade is lit by the sky, so its colour is partly the sky's. The pass takes the sky's light for the way the surface faces (`Sky::harmonics.irradiance`, nine coefficients, a few multiplies, no texture read), keeps its hue (divided by its own brightness, so a dim sky doesn't darken the shade, and a bright one doesn't wash it out) and multiplies the shade by it, `ToonStyle::ambient` of the way from no change to all of it (0.5 to start). A sunset's shadows go purple and noon's go blue-grey, where before they were the look's own tint at every hour.

What it doesn't do: it follows the sky's colour and not how bright it is, so night shadows are as light as noon's. The probes' light (a room lit through a window) isn't read either, only the sky's.
