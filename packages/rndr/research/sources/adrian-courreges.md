# Adrian Courrèges — "Graphics Studies", Phase by Phase

A synthesis of Adrian Courrèges' frame-breakdown posts on [adriancourreges.com/blog](https://www.adriancourreges.com/blog/), written in my own words and organized to line up with [../RENDERING-PHILOSOPHY.md](../RENDERING-PHILOSOPHY.md) (Threat Interactive, "TI" below). Every factual point links to the post it comes from.

## 0. The source

Courrèges is a software engineer (his day job includes porting and optimizing games for Nintendo Switch / Tegra X1). He captures a single frame of a shipped game in a GPU debugger (RenderDoc; PIX for DX9; a custom ReShade fork for MGS V), then walks through every pass in order, showing intermediate render targets and explaining the technique. Where he can't tell, he says he's guessing. He sometimes reads shader bytecode to confirm a formula. These are reverse-engineering write-ups, not opinion pieces: the "philosophy" has to be read out of what he chooses to praise or criticize.

**Posts covered (all read in full):**

| Game / topic | Engine | Game year | Post (date) | Capture setup |
|---|---|---|---|---|
| Deus Ex: Human Revolution | Crystal engine (modified), DX11 | 2011 | [DXHR study](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/) (Mar 2015) | PC, RenderDoc |
| Supreme Commander | Moho, DX9 | 2007 | [SupCom study](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/) (Jun 2015) | PC, PIX |
| GTA V, part 1 "Dissecting a Frame" | RAGE, DX11 | 2013 (PC 2015) | [GTA V study](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/) (Nov 2015) | PC DX11, RenderDoc |
| GTA V, part 2 "LOD and Reflections" | RAGE | — | [GTA V part 2](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-2/) | — |
| GTA V, part 3 "Post-Effects" | RAGE | — | [GTA V part 3](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-3/) | — |
| DOOM (2016) | id Tech 6, Vulkan | 2016 | [DOOM study](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/) (Sep 2016) | GTX 980, Ultra, RenderDoc |
| Metal Gear Solid V: The Phantom Pain | Fox Engine, DX11 | 2015 | [MGS V study](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/) (Dec 2017) | PC, max settings, custom ReShade hooks |
| *Related:* Beware of Transparent Pixels | — | — | [Transparent pixels](https://www.adriancourreges.com/blog/2017/05/09/beware-of-transparent-pixels/) (May 2017) | — |
| *Related:* UE4 Optimized Post-Effects | UE4 4.18–4.22 | — | [UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/) (Dec 2018) | Tegra X1 @ 768 MHz |
| *Index:* Graphics Studies Compilation | — | — | [Compilation](https://www.adriancourreges.com/blog/2020/12/29/graphics-studies-compilation/) (Dec 2020) | — |

The compilation post is a list of frame studies by *other* authors (Moniem, López, Török, Galvan, Piquet, etc.). Those studies are not covered here.

**Caveats.**
- **No timings, mostly.** Apart from DOOM's "whole frame under 16 ms" on a GTX 980 and the Tegra X1 numbers in the UE4 post, he gives **no per-pass milliseconds**. The DXHR post has a timeline chart but no numbers in the text. Cost arguments are made with draw-call, texture and render-target counts, resolutions and formats. This is the biggest methodological difference from TI, whose analysis is built on per-draw costs.
- **One frame per game.** Each study shows one scene, sometimes with a bonus scene. Features absent from that frame (sky in MGS V, DOF in the DOOM main frame) aren't described.
- **Dated.** The studies cover 2007–2016 games, written 2015–2017. Courrèges' general statements (e.g. "deferred can't use MSAA") reflect that era's common view.
- **Anchors.** His headings have no anchor IDs. Where a figure inside the relevant section has an `id`, the link uses it (e.g. `#a_02_gbuffers`). A link without `#` means there was no anchor near that section.
- "*(Inference)*" marks my own reading rather than his statement.

---

## 1. Recurring themes / the author's perspective

1. **Re-use and amortize work.** He singles out reuse as the reason DOOM's quality and speed coexist: the frame leans heavily on data from earlier frames, such as cached shadow tiles and last frame's color for SSR ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_51_grain)). The same instinct shows in his praise of GTA V's shadow-blur early-out ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_07_shadow)) and MGS V's culling of DOF sprites in the vertex shader ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#30_dof)).
2. **Never shade a pixel twice.** He keeps pointing out how engines avoid overdraw:
   - early-Z, through front-to-back order ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_02_gbuffers));
   - an EQUAL depth test after a prepass, which DXHR describes as zero overdraw ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_opaque), [DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_20_light));
   - a terrain occluder prepass ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#04_gbuffers)).
3. **Pack data tightly; reuse spare channels.** He enjoys finding meaning in alpha channels:
   - AO stored in the normal buffer's alpha (DXHR);
   - an "interactable" flag in the light map's alpha (DXHR);
   - emissive brightness in alpha for LDR bloom (DXHR, SupCom);
   - pre-tonemap luminance in alpha (MGS V);
   - two-channel normals (SupCom).

   [DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#c_silhouette_lightmap), [SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#supcomNormalExpl), [MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)
4. **Hand-made content beats automation for LOD.** He believes Rockstar's distant meshes were hand-tuned by artists for days, because mesh-reduction tools can't produce them. He calls LOD the area where Rockstar is furthest ahead of its competitors ([GTA V part 2](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-2/#3js_gta_hill)).
5. **Spend where the eye looks.** He accepts that GTA V's skin SSS is expensive for a local gain, because players look at faces ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_11_sss)).
6. **Physically correct beats cheap-but-wrong, where it shows.** He is most opinionated about DOF:
   - Gaussian DOF is the "naive" approach: it can't make bokeh and it bleeds.
   - Near/far separation with flat-kernel blur is "correct" ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_80_dof), [UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_bokehdof)).
7. **Optimize without changing the look.** His own UE4 work aims to keep vanilla visuals while cutting cost: a 15 ms → 2 ms DOF and a ~2× cheaper SSAO, with the SSAO made usable *without* TAA ([UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_ssao)).
8. **Artist control.** He notes approvingly how far Fox Engine keeps artists in charge: LUT round-tripping through screenshots, and hand-placed darken/lighten sprites drawn after AA ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#80_finaltouch)).
9. **He is not polemical.** He praises the AA of every game he covers: FXAA in MGS V, GTA V and DXHR, TAA in DOOM. There is no anti-TAA stance; he says DOOM's TAA is far better than FXAA ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_40_taa_mb)).

---

## 2. Frame structure & targets

| | DXHR | SupCom | GTA V | DOOM | MGS V |
|---|---|---|---|---|---|
| Draw calls | 166 prepass + 52 shadow + 253 opaque/transparent + 317 UI ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_ui)) | UI = 1 draw ([SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#b_96_wireframe)) | 4155 total ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_38_final)) | 1331 ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_51_grain)) | 2331 ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#80_finaltouch)) |
| Textures / RTs | — | — | 1113 / 88 | 132 / 50 | 623 / 73 |
| Frame time | not given | not given | not given | < 16 ms, GTX 980 Ultra | not given |
| Lighting space | LDR | LDR | HDR (RGB16F) | HDR float | HDR until an early tonemap, then LDR |

- DOOM's low texture count (132) comes from megatexture virtual texturing: shaders read from a few huge 16k×8k physical pages ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/)). *(Inference)*
- **Frame order is the lens he uses throughout.** Each post is a chronological pass list. That makes it easy to see design choices like these:
  - MGS V tonemaps *before* transparents, SSR, DOF and bloom, then works in LDR ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)).
  - DOOM blurs the scene *before* transparents so glass can sample the blur chain ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_34_transparency)).

## 3. Clears

He barely discusses clears. Two observations use the *cleared value as data*:
- DOOM's velocity target starts at (1,1), shown as yellow. Any pixel still at that value is static, and its velocity is derived from depth and camera motion ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_11_depth_map)).
- DXHR's shadow mask is cleared to white, meaning fully lit, and lights write their shadowing into it ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/)).

TI's "clear only what must be cleared" topic has no counterpart here.

## 4. Depth prepass, visibility & culling

| Game | Prepass | Later opaque pass |
|---|---|---|
| **MGS V** | **Terrain only.** Heightmap tiles (16-bit float heightmap), each a 16×16-vertex grid displaced in the vertex shader, about 150 draws. He notes it doesn't help much in this indoor shot, but in open terrain hills occlude guards, trees and villages, which then fail early-Z and skip texture fetches and G-buffer writes ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#02_depth_pp)) | G-buffer order: scene opaques, then **terrain again**, then decals ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#04_gbuffers)) |
| **DOOM** | **Full** opaque depth prepass: weapon, then static, then dynamic. Dynamic meshes also write 2-channel velocity from vertex-shader position deltas ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_11_depth_map)) | Forward pass with depth test **EQUAL** ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_20_light)) |
| **DXHR** | **Full** "normal + depth" prepass (light pre-pass architecture), 166 draws, writing normals too ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_normal)) | Second full geometry pass with depth **EQUAL**, depth writes off: "0 overdraw" ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_opaque)) |
| **GTA V** | None. The G-buffer pass is drawn **front-to-back** to get early-Z rejection. He calls back-to-front the worst case for heavy pixel shaders ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_02_gbuffers)) | — |

**Culling.**
- **DOOM:** mostly the Umbra middleware, plus GPU occlusion queries on boxes grouping several meshes. Results are read a frame or more later to avoid stalls, so the logic must be conservative to prevent popping ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/)).
- **GTA V:** a compute shader decides per object whether it's drawn and at what LOD. For example, grass and flowers are dropped beyond a distance. On PS3 this ran on the SPUs ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/)).
- **SupCom:** the CPU keeps a full terrain mesh, re-tessellates it on zoom changes, and sends only the visible sub-mesh ([SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#a_frustum_cull)).

## 5. Geometry & LOD

- **GTA V hand-built far LODs:**
  - Vinewood Hills (several km², dozens of buildings) becomes a single draw of about 2,500 triangles with one diffuse texture.
  - Several Little Seoul blocks are one draw.
  - The same low-poly meshes feed the per-frame reflection cubemap.

  [GTA V part 2](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-2/#3js_gta_hill)
- **Distant lights as geometry:** every distant light dot is a quad with a 32×32 sprite, instanced, adding up to tens of thousands of polygons. Distant cars collapse to two headlight sprites before swapping to a mesh ([GTA V part 2](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-2/#a_01_light_bulb)).
- **Streaming as a design constraint:**
  - The character-switch camera animation covers about 5 s of catch-up streaming.
  - Planes were made slower than in reality so streaming keeps up.
  - PC has a "High Detail Streaming While Flying" option.

  [GTA V part 2](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-2/)
- **LOD transitions by dithering ("alpha stippling"):**
  - GTA V discards every other pixel in a checkerboard pattern, `(x+y)%2`, while a mesh transitions. He shows this is for LOD fading, not fill-rate savings: GPUs shade 2×2 quads, so skipping single pixels saves nothing.
  - A dithered flag is stored in the diffuse alpha.
  - A later post-process pass reads that flag and averages up to two neighbors, at constant cost. He notes that leftover checkerboards still show sometimes.

  [GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#gtav_dithering), [smoothing](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_30_dither)
- **SupCom LOD:** low-poly units and smaller textures when zoomed out. Shadows, decals and props stop drawing beyond a distance. Trees are instanced ([SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#c_lod)).
- **Don't model what's never seen.** Some MGS V meshes simply lack hidden surfaces; there is no face under a gas mask. He presents this as a sensible optimization ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#90_ishmael_mask)).
- **MGS V velocity shortcut:** barely-moving characters are treated as static for velocity, which avoids skinning them twice ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)).

## 6. G-buffer / forward / deferred & material packing

**Architectures he documents:**

| Game | Architecture |
|---|---|
| DXHR | **Light pre-pass** ("deferred lighting"). He calls it a precursor of Forward+ ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/)) |
| SupCom | Forward. Terrain normals are built in their own pass first ([SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/)) |
| GTA V | Classic **deferred**, MRT with 4 color targets plus depth-stencil ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_02_gbuffers)) |
| DOOM | **Clustered forward** that also writes a "thin G-buffer". He calls it a clever hybrid ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_21_cluster)) |
| MGS V | **Deferred**, "relatively light" G-buffer ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#04_gbuffers)) |

**Formats and channels:**

| Game | Targets |
|---|---|
| **GTA V** ([link](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_02_gbuffers)) | All RGBA8. **Diffuse:** albedo, with *sun direct light already applied*; A = dither/blend flag. **Normal:** RGB normal; A = a mask for some near plants (unsure). **Specular:** R = intensity, G = glossiness, B = Fresnel. **Irradiance:** R = sun irradiance, G = probably a second light, B = emissive; A marks skin and vegetation. **Depth:** logarithmic, reversed-Z. **Stencil:** category IDs (0x89 player, 0x82 player vehicle, 0x01 NPC, 0x02 vehicles, 0x03 foliage, 0x07 sky). About 1,900 draws |
| **MGS V** ([link](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#04_gbuffers)) | 3× B8G8R8A8. **Albedo:** RGB; A = opacity/transmittance (0 for foliage). **Normal:** RGB; A = view-dependent roughness coefficient. **Specular:** R = roughness, G = specular, B = **material ID**, A = SSS translucency (skin/hair). **Depth:** 32-bit float **reversed** for open-world precision |
| **DOOM** ([link](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_21_cluster)) | Float HDR lighting target, plus normals in **R16G16F**, specular in **RGBA8** (A = smoothness), and a **160×120** megatexture feedback buffer written in the same pass |
| **DXHR** ([link](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_ssao)) | Normal buffer RGB = normal, A = SSAO (written later). Light buffer RGB = accumulated irradiance, A = interactable-object flag |
| **SupCom** ([link](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#supcomNormalExpl)) | Terrain normals: stratum/decal normals in **RG only**, with Z reconstructed as √(1−x²−y²); the bicubic-filtered base terrain normal (from a 512² baked map) in **BA**; then merged into a full RGB normal. Unit "specular" texture: R = env-reflection amount, G = sun specular, B = bloom brightness, A = team-color mask ([mesh structure](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/)) |

**Decals:**
- DOOM applies decals inside the forward pass, from a decal atlas indexed per cluster ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_20_light)).
- MGS V draws decals after terrain in the G-buffer pass ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#04_gbuffers)).
- SupCom modulates normals first, then applies albedo after lighting. Its map has 861 decal instances from 21 unique decals ([SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#b_albedo_decals)).
- DXHR draws decals in the transparent pass ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_transparent)).

**His framing.** He argues that clustered forward handles more lights than plain forward and is cheaper than deferred, because deferred must write and read several G-buffers ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_21_cluster)). He also says deferred's advantage is shading only the pixels a light touches ([GTA V part 2](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-2/#a_45_lamppost)).

## 7. Deferred lighting & BRDF

- **Light volumes:**
  - **GTA V:** each local light is a tessellated octahedron reshaped in the vertex shader to fit the light's halo, untextured, so that only covered pixels run the lighting shader. He contrasts this with forward rendering, which evaluates many lights per fragment even when they don't reach it ([GTA V part 2](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-2/#a_35_light)).
  - **MGS V:** non-shadowing point and spot lights are drawn as volumes at full resolution, each writing **separate diffuse and specular HDR buffers** at once. Shadow-casting lights come next, then the sun from an SH sphere map. Albedo is applied only at the combine: albedo × diffuse + specular, × SSAO, then fog from a depth-indexed fog LUT ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#12_nonshadow_diffuse)).
  - **DXHR:** 45 point lights accumulated as volumes into a light map that reads only normal + AO and depth; material specularity is applied in the second geometry pass ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_light_prepass)).
- **Stencil:** none of the posts says whether light volumes are stencil-masked. GTA V does use stencil IDs to isolate the player for SSS ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_11_sss)).
- **Clustered (DOOM):**
  - 16×8 screen tiles × 24 logarithmic depth slices = **3072 clusters**.
  - The CPU voxelizes lights, decals and probes into per-cluster index lists (up to 256 of each), which the GPU reads through an offset indirection.
  - He judges the CPU cost worthwhile for the GPU work it saves.

  [DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#doom_2016_frustum)
- **GTA V lighting quirk:** sun direct lighting is folded into the diffuse G-buffer output, and sun irradiance into the irradiance target, before the combine pass ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_02_gbuffers)).
- **SSS:** GTA V runs a screen-space SSS pass, selecting player pixels by stencil 0x89 and skin pixels by an alpha mask. It applies to NPCs too ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_11_sss)). MGS V stores an SSS translucency term in the G-buffer ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#04_gbuffers)).
- **BRDF:** he never identifies the diffuse or specular BRDF in any game. MGS V's material-ID channel is noted, but not how it's used ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#04_gbuffers)).

## 8. Shadows

| Game | Shadow setup |
|---|---|
| **GTA V** | 4-cascade **CSM** packed into **1024×4096** (four 1024² maps), about 1,000 draws thanks to frustum culling. Sun shadows go in R, cloud shadows in R+G. The maps are **sampled with a dither**, then sun and cloud are merged and given a depth-aware blur, stored in the specular target's alpha. The blur has an **early-out**: a 1/8-res buffer built with 4 `Gather()` calls flags fully lit pixels, which skip the heavy blur ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_07_shadow)) |
| **DOOM** | One **8k×8k atlas**, one tile per shadowing light, sized by distance. Tiles are **cached across frames** and regenerated only when something dynamic moves in the light. The static part is cached and dynamic meshes are composited on top ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_light_depth)) |
| **MGS V** | Two ceiling spot lights each get a **4096×4096** map at max settings ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#14_shadows)) |
| **DXHR** | **PSSM**. Two lights, each a 1024² tile in a 4096×3072 texture. Only 52 draws, because only the biggest objects are marked as casters, plus frustum culling. Results resolve into an **RGBA8 shadow mask**, one channel per light (up to 4), holding fractional PCF values ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/)) |
| **SupCom** | **LiSPSM** (light-space perspective SM) at 1024², with PCF on units, which looks blocky. The ground uses a 5×5 separable Gaussian-blurred map that looks like a half-finished VSM: there's a `DepthToVariancePS` symbol but no moments are stored ([SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#b_shadow_map_build)) |

## 9. GI & sky

- **MGS V irradiance:**
  - Designer-placed zones each own a **2nd-order SH** irradiance set: 9 RGB coefficients, baked offline (he guesses from captured cubemaps).
  - Each frame the SH sets are expanded into 16×16 tiles of an HDR atlas.
  - He argues SH beats irradiance cubemaps on memory and bandwidth.
  - Each zone's bounding volume is then rasterized into a **half-res HDR diffuse buffer**, accumulated additively.
  - The buffer is upscaled with a **bilateral upscale using full-res depth**, so edges stay crisp. He says it looks nearly full-res.

  [MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#10_diffuse_sh)
- **GTA V:** no GI system is described. Ambient comes through the irradiance target and SSAO. *(Inference: the per-frame cubemap probably also serves as ambient specular.)*
- **Sky (GTA V):**
  - The sky is one dome mesh drawn in one draw call, using Perlin-like noise textures.
  - Clouds are a horizon **ring mesh** with seamless 2048×512 density and normal maps.
  - Volumetric light shafts are ray-marched against the sun shadow map at half resolution, then blurred.
  - Fog hides low-poly distant buildings.

  [GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_25_atm)
- DOOM applies fog in its combine compute shader ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_31_combine)). MGS V uses a depth-indexed fog LUT ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)). The MGS V post doesn't cover the sky.

## 10. Ambient occlusion

| Game | AO |
|---|---|
| **MGS V** | **Two SSAO passes, combined in a compute shader.** (1) **Line-Integral SSAO** (from Toy Story 3): half-res, 5 taps, written to RGBA8 with AO in alpha and linear depth encoded in RGB, so the depth-aware blur needs one fetch. (2) A **Scalable Ambient Obscurance** variant: half-res, 11 taps, reads the G-buffer normal directly, no depth mips, tuned to emphasize high-frequency detail. Each gets two depth-aware separable blurs ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)) |
| **GTA V** | Half-res from linear depth, then a 2-pass depth-aware blur ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_09_ssao)) |
| **DOOM** | Half-res from depth, normal and specular. The raw result is noisy. Also used for **specular occlusion** ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/)) |
| **DXHR** | Depth-only SSAO, a **19×19** compute blur (pixel-shader fallback), stored in the normal buffer's alpha ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_ssao)) |
| **His UE4 patch** | Runs UE4's SSAO at **half res** with a depth-aware separable blur that rejects taps across depth gaps. On Tegra X1, a large-radius 720p case went from 4 ms to 2 ms; Dragon Quest XI S saw a 3× gain. He recommends it outright when TAA is off, because vanilla UE4 SSAO is "too noisy" without TAA. With TAA on, full res can alias less ([UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_ssao)) |

## 11. Reflections

- **GTA V cubemap:**
  - A **real-time cubemap every frame**: 6 × 128² HDR faces, about 30 low-poly draws each, scenery only.
  - That's why your car reflects the city but not other cars or people.
  - It's then converted to a **dual-paraboloid map** (2 × 128²). He reasons this means fewer texels to fetch, the top hemisphere gets most lookups, and there are no cube-seam mip problems.

  [GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_01_cube_face_progress)
- **GTA V planar reflections:**
  - Water gets a **240×120** upside-down re-render (about 650 draws) that includes characters.
  - A refraction map adds depth-tinted water and caustics.
  - Water combines the two with Fresnel-based offsets and bump maps.
  - Mirrors use the same method but are skipped (shown black) when off-screen or far away. He notes their low resolution is obvious on a flat mirror.

  [GTA V part 2](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-2/#a_10_reflection)
- **GTA V wet-road headlights:** these come from the deferred lights' specular, not from the cubemap ([GTA V part 2](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-2/#a_45_lamppost)).
- **DOOM SSR:**
  - A pixel-shader SSR traces using depth, normal and specular, and takes color from the **previous frame**: post-transparency, pre-tonemap, reprojected.
  - Several dozen static **128² cubemap probes**, indexed per cluster, are the fallback where SSR misses.
  - He finds the SSR subtle enough that you don't notice it fading as you look down.

  [DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#webglDoom2016_cb_70)
- **MGS V:**
  - **Half-res SSR**, 4 equidistant depth samples per ray, modulated by roughness, faded at screen edges, then Gaussian-blurred to hide noise.
  - Glass uses baked **256² HDR probes**, with variants per time of day and per four weather states (sunny, cloudy, rainy, stormy). He stresses how many permutations that means.

  [MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#webglmgsv_cb_20_70)
- **DXHR:** some meshes sample a 128² environment cube ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_opaque)).
- **SupCom:** mirrored unit re-render into a reflection map, plus a skybox. The sea quad's refraction offsets pull in off-screen texels, which show as black edges hidden by a UI border ([SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#b_all_meshes)).

## 12. Anti-aliasing (incl. temporal)

| Game | AA |
|---|---|
| **MGS V** | **FXAA only.** He explains the jaggies as a deferred-renderer limitation: each pixel stores one sample, while a forward renderer could rely on MSAA ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#55_fxaa)) |
| **GTA V** | FXAA if selected, which he hedges on. MSAA isn't discussed ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_37_dist)) |
| **DXHR** | DLAA, MLAA or FXAA options, with FXAA shown ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/)) |
| **DOOM** | **TAA** reprojected with the velocity buffer. The projection is shifted by **half a pixel every other frame**, a two-position jitter. He praises it for smoothing edges *and* removing specular "pop" pixels, and says it is "far better" than FXAA ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_40_taa_mb)) |

- **His view of TAA:** he treats TAA as the quality upgrade over post-process AA, and flags no ghosting or blur concerns. In the UE4 post he mentions TAA mainly as something effects lean on: vanilla SSAO is noisy without it, DOF can optionally skip it, and dynamic resolution glitches temporal passes ([UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_dynres)).
- **His UE4 DOF option:** GatherDOF exposes a `NoTAA` switch so DOF doesn't use TAA for smoothing ([UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_bokehdof)).

## 13. Transparency, particles, VFX (incl. reduced-resolution tricks)

- **DOOM:**
  - **Particle simulation** runs on the GPU in compute and collides against depth and normals.
  - **Particle lighting is decoupled from screen resolution:** each sprite is lit in world space, with shadow lookups, into a tile of a 4k atlas (e.g. 64² tiles, sized by distance and settings), then upscaled onto the full-res texture when drawn.
  - **Glass:** the opaque scene is downscaled to a mip-like chain (down to about 40 px) with separable blurs. Each glass pixel picks and lerps the two nearest blur levels, so frosting varies per pixel, driven by decals.
  - **Heat distortion** goes into a low-res map (RG = offset, B = blur) applied in the final post pass.

  [DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_34_transparency), [glass](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_70_glass)
- **MGS V:**
  - Emissives and glass are drawn *after* tonemapping, in LDR.
  - Heat distortion is done by several copy-and-stretch draws.
  - Then decals, then fire and smoke particles.
  - He doesn't state particle resolution.

  [MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#21_distortion)
- **GTA V:** all transparents (glass, windshield, dust) in **11 draws**, using heavy instancing ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_28_transp)).
- **DXHR:** depth test LESS_EQUAL with writes off. Light halos are **procedural icosahedron meshes** scaled to the light radius, with falloff computed from scene depth and no texture ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_transparent)).
- **Alpha hygiene:**
  - Fully transparent texels still bleed their RGB through bilinear filtering and mip generation.
  - Artists should edge-pad (flood-fill) the color into transparent texels; GTA V's foliage atlas does this.
  - Programmers should use **premultiplied alpha**, blending with (ONE, ONE_MINUS_SRC_ALPHA).

  [Transparent pixels](https://www.adriancourreges.com/blog/2017/05/09/beware-of-transparent-pixels/#a_01_foliage)

## 14. Post-processing

**Tonemapping & exposure**

| Game | Tonemap | Exposure |
|---|---|---|
| GTA V | **Hable / Uncharted 2** filmic, confirmed from bytecode. He notes it desaturates shadows less than Reinhard ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/)) | 1/4-res downsample, compute average luminance into 1×1. Adaptation is gradual and **faster dark→bright than bright→dark**, like an eye |
| DOOM | **Hable / Uncharted 2**, plus color grading. The red tint comes from grading ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_50_tonemap)) | Repeated halving to a 2×2 luminance map |
| MGS V | **Custom curve:** identity up to 0.6, then a shoulder approaching 1 (B ≈ 0.4533). Applied *early*, with gamma, storing pre-tonemap luminance in alpha ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)) | Not described |
| DXHR / SupCom | LDR pipelines. DXHR applies gamma, then its "gold filter" shader ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_fxaa)) | — |

**Color grading.** MGS V uses a 16³ LUT stored as a 256×16 strip and sampled as a 3D texture with hardware trilinear filtering. Artists grade a screenshot with the LUT strip embedded in a corner, and the strip is extracted afterwards. Bloom is added before the LUT ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#50_color_grading)).

**Bloom**
- **MGS V:** 1/4-res bright pass keyed on the stored HDR luminance. Procedural lens flares and chromatic aberration are generated from the bright pass. Then **4 Kawase blur iterations**, which he describes as Gaussian-like blur at lower cost ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)).
- **GTA V:** bright pass with an exposure-derived threshold, down to 1/16, back up to 1/2 ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/)).
- **DOOM:** separable Gaussians over a downscale chain, giving a 1/4-res HDR bloom ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/)).
- **DXHR / SupCom:** LDR bloom driven by an emissive/brightness value in alpha, with ½→¼ downscales and Gaussian blur, added on top ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_bloom), [SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#b_15_bloom)).

**Depth of field (his most opinionated topic)**

| Approach | Where | His verdict |
|---|---|---|
| Single 2-layer Gaussian lerped by depth | DXHR (cutscenes only) | "the most basic" ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#b_dof_final)) |
| Signed CoC (−1 to 1); front-CoC map blurred so foreground edges spread; **full-res two-pass compute** blur whose kernel follows CoC and rejects bad bleed | GTA V | Explains why the sign matters: foreground may bleed onto what's behind it, background must not ([GTA V part 3](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-3/#a_30_dof)) |
| Sprite scattering, one bokeh sprite per pixel; sprites binned into ½, ¼, ⅛, 1/16-res buffers with off-level sprites killed in the vertex shader | MGS V | Beautiful, but an overdraw hog at large radii ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#30_dof)) |
| Near/far split; far field never samples the in-focus area; half-res 64-tap flat disk, then a 16-tap max ("McIntosh") fill pass | DOOM | "among the ones which gives the best results" ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_81_dof_far)) |
| His **GatherDOF** for UE4 (based on DOOM/CryEngine 3): polygonal sample sets from a square-to-disk mapping, a max-filter flood fill, and a full-res depth composite for sharp in-focus edges | Shipped modified in Pikmin 4 | 15 ms → 2 ms on X1 versus scatter BokehDOF; up to 10× faster at large radii. BokehDOF scatters about 2M quads at 1080p and leaves an unblurred screen border, visible in Octopath Traveler ([UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_bokehdof)) |

His general rule: Gaussian kernels are fine for bloom but wrong for bokeh, which needs a flat kernel. Doing DOF in one pass invites bleeding ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_80_dof)).

**Motion blur**
- **MGS V:** McGuire et al. 2012-style tile max-velocity blur. Velocity comes from a dynamic-mesh pass (R = mask, BA = velocity) composited over velocity reconstructed from depth for static geometry ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)).
- **GTA V:** a hybrid. A directional blur from camera rotation only, with the player masked out by stencil ([GTA V part 3](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-3/)).
- **DOOM:** combined with the TAA pass ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_40_taa_mb)).

**Lens effects**
- **GTA V:**
  - Sun streaks from 12 rotated quads; 70 flare sprites along the sun-to-center axis.
  - Flare size follows the simulated aperture, shrinking as exposure adapts.
  - Almost no flares in first person, because that view represents an eye, not a camera.
  - Sprite anamorphic streaks for headlights.
  - A lens-distortion pass with slight red-channel chromatic aberration at the frame edges.

  [GTA V part 3](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-3/#a_02_aperture), [lens distortion](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_37_dist)
- **MGS V:** sprite lens dirt and anamorphic streaks, about a dozen draws into a half-res buffer. He jokes that you can never have too many flares. Artists' darken/lighten sprite masks come after FXAA ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#40_dirt_progress)).
- **DOOM:** vignette, dirt and flare in the final shader; subtle film grain added together with the UI composite ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_51_grain)).

**Dynamic resolution.** He wrote a simple two-level dynamic-resolution patch for UE4.18:
- It's reactive, using last frame's GPU timestamps.
- Set the budget conservatively, e.g. 14–15 ms for 60 FPS.
- Keep render targets at max size to avoid reallocation hitches.

It glitches temporal effects, so for games using TAA he recommends UE 4.19+ temporal upscaling instead. It shipped in Dragon Quest XI S on Switch ([UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_dynres)).

## 15. UI

- **SupCom:** the entire UI is **one draw call** (1,158 triangles) from a single 1024² atlas that is rebuilt when the selection changes. He calls it beautifully optimized ([SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#b_96_wireframe)).
- **DOOM:** UI goes to its **own LDR, premultiplied-alpha target**, about 120 unbatched draws, so whole-UI filters can run in one pass. It's composited at the end, with film grain ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/)).
- **GTA V:** the minimap is tiled, drawing only visible tiles at one draw each, clipped with a scissor. Roads are **vector meshes** that stay sharp at any zoom ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_38_final)).
- **DXHR:**
  - 317 UI draws ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_ui)).
  - The interactable-object outline is built from the light-map alpha flag with a Sobel edge filter, so occluders correctly cut the outline. It writes brightness so bloom makes it glow ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#c_silhouette_final)).
- **UI textures:** premultiplied alpha, or at least edge-padding ([Transparent pixels](https://www.adriancourreges.com/blog/2017/05/09/beware-of-transparent-pixels/)).

---

## 16. Per-game pipelines side by side

| Phase | DXHR (2011) | SupCom (2007) | GTA V (2013/15) | DOOM (2016) | MGS V (2015) |
|---|---|---|---|---|---|
| Architecture | Light pre-pass | Forward | Deferred | Clustered forward + thin G-buffer | Deferred |
| Prepass | Full normal + depth | Terrain normal pass | None (front-to-back) | Full depth + dynamic velocity | Terrain-only depth |
| Culling / LOD | Big casters only for shadows | CPU terrain sub-mesh, unit LOD | Compute LOD/cull, hand-made far LODs, dither stipple | Umbra + async GPU occlusion queries | — |
| G-buffer | Normal (+AO in A) | RG two-channel normals | 4× RGBA8 + log reverse-Z + stencil IDs | R16G16F normal, RGBA8 spec | 3× BGRA8 + 32F reverse-Z, material ID |
| Lighting | 45 light volumes into light map, 2nd geometry pass with EQUAL | Sun only | Octahedron light volumes, sun pre-applied | 16×8×24 clusters, ≤256 lights/decals/probes | Volumes into separate diffuse + spec HDR, albedo at combine |
| Shadows | PSSM 1024² tiles, RGBA8 4-light mask | LiSPSM 1024², pseudo-VSM ground blur | 4× CSM in 1024×4096, dithered, blur with early-out | Cached 8k atlas | 2 × 4096² spot maps |
| GI | — | — | — | Static probes (specular) | Baked SH zones, half-res + bilateral upscale |
| AO | 19×19-blurred SSAO | — | Half-res + depth-aware blur | Half-res, also spec occlusion | LISSAO + SAO, half-res, combined |
| Reflections | 128² env cube | Mirrored re-render | Per-frame cube → dual paraboloid; 240×120 planar | SSR (prev frame) + 128² probes | Half-res SSR + baked 256² probes ×ToD×weather |
| AA | FXAA/MLAA/DLAA | — | FXAA | TAA, 2-position ½-px jitter | FXAA |
| Transparents / VFX | Procedural icosahedron halos | Particles after meshes | 11 instanced draws, dither-heal post | Atlas-lit particles, blur-chain glass, distortion map | Post-tonemap LDR, copy-stretch distortion |
| Tonemap | LDR + gold filter | LDR | Hable, asymmetric adaptation | Hable + grade | Linear-to-0.6 + shoulder, early |
| Bloom | LDR alpha-emissive Gaussian | Same | 1/16 down, 1/2 up | 1/4-res Gaussian chain | 1/4 bright pass + 4× Kawase |
| DOF | 2-layer Gaussian | — | Signed CoC, full-res compute | Near/far, 64-tap disk + max fill | Multi-res sprite scatter |
| Motion blur | — | — | Camera rotation only | With TAA | Tile max-velocity |
| UI | 317 draws | 1 draw, atlas | Tiled vector minimap | Separate premultiplied RT | (Artist sprite masks) |

---

## 17. Techniques worth copying (from his studies)

**Visibility and geometry**
1. **A terrain-only (big-occluder) depth prepass** that is vertex-only and heightmap-driven, with terrain shaded again *after* the rest of the scene ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#04_gbuffers)).
2. **A full prepass + EQUAL depth test** when shading is expensive and the prepass is cheap ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_20_light), [DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_opaque)).
3. **Front-to-back sorting** whenever there's no prepass ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_02_gbuffers)).
4. **Hand-authored aggregate far LODs** (whole districts in one draw) and instanced light-sprite impostors ([GTA V part 2](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-2/)).

**Velocity**

5. **Velocity only for truly dynamic meshes,** reconstructing the rest from depth. Treat barely-moving skinned meshes as static ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/), [DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_11_depth_map)).

**Buffers and data packing**

6. **Reversed (float) depth** for long draw distances ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_02_gbuffers), [MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#04_gbuffers)).
7. **A compact 8-bit G-buffer with a material ID,** plus lighting accumulated **without albedo** into separate diffuse and specular buffers ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#12_nonshadow_diffuse)).
8. **Stencil category IDs** to scope expensive passes like SSS to the pixels that need them ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_11_sss)).
9. **Two-channel normals** ([SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#supcomNormalExpl)) and **an 8-bit, multi-light shadow mask** ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/)).

**Shadows**

10. **Cache static shadow-map content** and composite dynamic casters on top ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_light_depth)).
11. **Shadow-caster selection:** only large objects cast ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/)).
12. **Early-out masks for expensive filters** (GTA V's 1/8-res "fully lit" buffer) ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_07_shadow)).

**GI, AO and reflections**

13. **Baked SH irradiance volumes,** lit at half res with a depth-guided bilateral upscale ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#10_diffuse_sh)).
14. **Half-res AO with depth-aware separable blur** that stands on its own without TAA ([UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_ssao), [GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_09_ssao)).
15. **Packing linear depth next to AO** so the blur needs one fetch ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)).
16. **SSR with a probe fallback,** and a cheap low-poly per-frame reflection cubemap / dual-paraboloid map ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_31_combine), [GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/)).

**Transparency and VFX**

17. **Particle lighting in a fixed-size atlas,** independent of screen resolution ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/)).
18. **A blur-chain for per-pixel glass roughness** ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_70_glass)).
19. **Procedural light-halo meshes** instead of textured billboards ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_transparent)).
20. **Premultiplied alpha** and edge-padded textures ([Transparent pixels](https://www.adriancourreges.com/blog/2017/05/09/beware-of-transparent-pixels/)).

**Post-processing**

21. **Gather-based near/far DOF** with a flat kernel and a max-filter fill instead of sprite scattering ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_80_dof), [UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_bokehdof)).
22. **Kawase bloom** ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)).
23. **Asymmetric eye-like exposure adaptation** ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/)).
24. **Screenshot-embedded LUT authoring** ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#mgsv_color_garding_lut)).

**UI**

25. **The UI in one atlas draw,** or at least in its own target ([SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#b_96_wireframe), [DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/)).

## 18. Trade-offs / weaknesses observed

- **GTA V dither stippling** leaves visible checkerboards that the heal filter misses ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_30_dither)).
- **GTA V reflections:**
  - The cubemap has no cars or characters, so other cars don't reflect ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/)).
  - Mirrors are visibly low-res, and turn black when culled ([GTA V part 2](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-2/)).
- **GTA V streaming:** flying outruns streaming, so pop-in appears and plane speed was reduced ([GTA V part 2](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-2/)).
- **GTA V SSS** is costly for a local gain, though he judges it worth it ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_11_sss)).
- **SSR limits** (DOOM, MGS V): no off-screen data; it fades when looking down and at screen edges. MGS V's SSR is noisy until blurred ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/), [MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)).
- **Probe permutations:** MGS V's baked probes explode in count across time of day × weather, and don't contain dynamic objects ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#webglmgsv_cb_20_70)).
- **Occlusion-query latency** forces conservative culling ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/)).
- **Sprite-scatter DOF** overdraws badly at large CoC. MGS V mitigates this with multi-res bins; UE4 BokehDOF also leaves an unblurred border ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#30_dof), [UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_bokehdof)).
- **Gather DOF** gets noisy at large radius ([UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_bokehdof)).
- **Large-radius SSAO thrashes the texture cache** (4–6 ms at 720p on X1) ([UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_ssao)).
- **Basic Gaussian DOF** (DXHR) is physically wrong and bleeds ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#b_dof_final), [DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_80_dof)).
- **SupCom:**
  - PCF unit shadows are blocky ([SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#b_shadow_map_build)).
  - Refraction samples outside the viewport and has to be hidden by the UI border ([SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#b_all_meshes)).
- **Jaggies with FXAA-only deferred pipelines** (MGS V), which he blames on deferred's single sample per pixel ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#55_fxaa)).
- **Dynamic resolution** glitches temporal effects ([UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_dynres)).

---

## 19. Agreement and disagreement with Threat Interactive

### MGS V / Fox Engine: TI's claims checked against Courrèges' capture

| TI claim ([RENDERING-PHILOSOPHY.md](../RENDERING-PHILOSOPHY.md) §6, 9, 16, 18) | What Courrèges found | Verdict |
|---|---|---|
| Lighting inputs are kept free of albedo; albedo is blended in at the resolve | Lights write separate diffuse and specular HDR buffers, and albedo × diffuse + specular happens only at the combine ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#12_nonshadow_diffuse)) | **Confirmed** |
| Material-ID-driven BRDF | The specular target's B channel holds a material ID ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#04_gbuffers)). He doesn't say how it's consumed (e.g. a LUT for specular color) | **Partially confirmed**: the ID exists, its use isn't documented |
| Terrain prepass, prepassed content shaded last | The prepass is terrain-only, and terrain is drawn again *after* the other opaques in the G-buffer pass ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#04_gbuffers)) | **Confirmed**, and a very close match to TI's partial-prepass prescription |
| Stenciled light volumes | Lights are drawn as volumes of influence; stencil isn't mentioned | **Volumes confirmed, stencil not addressed** |
| SH GI, half-res diffuse + bilateral upscale | Exactly this, with 2nd-order SH and a full-res-depth bilateral upscale ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#10_diffuse_sh)) | **Confirmed** |
| Kawase bloom | 4 Kawase iterations on a 1/4-res bright pass ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)) | **Confirmed** |
| "GT-like" tonemap | Identity up to 0.6, then a smooth shoulder ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)). This has a linear midsection and shoulder like GT but **no toe**. It's applied early, so later passes run in LDR | **Mostly consistent** (*inference*: "GT-like" fits the linear section, not the toe) |
| Separable motion blur | Described as McGuire-2012 **tile max-velocity** blur ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)). TI separately lists tiled max-velocity blur as a no-go | **Tension**: either TI refers to a different component of Fox's blur, or the two descriptions conflict. Courrèges notes the effect is barely visible in his frame |
| Two AO passes ("HBAO+ plus a second pass") | Two passes, but identified as **Line-Integral SSAO + an SAO variant**, both half-res, combined in compute ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)). HBAO+ isn't mentioned | **Two passes confirmed; the algorithm names differ** |
| Flaw: bad FXAA config | AA is FXAA-only ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#55_fxaa)). He doesn't evaluate the preset | Consistent (FXAA-only), but the config isn't examined |
| Velocity written in the base pass, never a separate geometry pass | Dynamic meshes get their **own velocity draw**, static velocity is reconstructed from depth, and barely-moving characters are skipped ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/)) | **Differs from TI's ideal**, but limited to genuinely dynamic meshes |
| Shadow maps ≈ screen density, ≤2048² | Two spot lights at **4096²** each at max PC settings ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#14_shadows)) | **Contradicts TI's rule** at max settings (*inference*: likely a PC quality-knob value) |
| 32-bit reverse-Z | 32-bit float, reversed ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#04_gbuffers)) | **Confirmed** |
| Compact G-buffer | 3× RGBA8 plus depth ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#04_gbuffers)). Normals are 8-bit RGB, not the RGB10A2 TI recommends | **Confirmed** (format differs) |
| Half-res min/max-depth VFX layers; sky dome with Bayer dither; auto exposure from the diffuse-only buffer | Not shown. Particle resolution isn't stated, the frame is indoors, and no exposure step is described | **Not covered** |

### Where Courrèges' material supports TI's positions
- **Partial prepass of big occluders:** MGS V's terrain-only prepass, and his reasoning (hills occlude villages, so their texture fetches are skipped), match TI's ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#04_gbuffers)).
- **Caching static shadows:** DOOM's cached atlas matches TI's Black Ops III favorite ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_light_depth)).
- **Selective shadow casters:** DXHR makes only big objects casters, in the same spirit as TI's floor exclusion ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/)).
- **Perspective shadow maps:** SupCom's LiSPSM is the kind of view-fitted shadow projection TI asks for ([SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#b_shadow_map_build)).
- **8-bit shadow masks:** DXHR's RGBA8 mask holds four lights' PCF ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/)).
- **Two-channel normals:** SupCom ([SupCom](https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/#supcomNormalExpl)).
- **Effects that don't need TAA:** his UE4 SSAO patch exists largely to make AO clean without TAA, and GatherDOF has a no-TAA mode. GTA V cleans its dithered shadows and stippled LODs with spatial filters, not temporal ones ([UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_ssao), [GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_30_dither)).
- **Hand-made LODs beat automated ones** ([GTA V part 2](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-2/#3js_gta_hill)).
- **A two-position jitter:** DOOM's TAA shifts the projection by half a pixel on alternate frames, close to TI's "two positions only" idea. Courrèges doesn't say whether the history is two frames or accumulated ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_40_taa_mb)).
- **Chromatic aberration only at frame edges** (GTA V) ([GTA V](https://www.adriancourreges.com/blog/2015/11/02/gta-v-graphics-study/#a_37_dist)).
- **UI in its own target** (DOOM) ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/)).

### Where he differs from, or is silent on, TI's positions
- **MSAA in deferred.** Courrèges repeats the conventional view that deferred renderers can't really use MSAA, so FXAA is used ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#55_fxaa)). TI's central claim is the opposite: MSAA belongs in every deferred renderer.
- **TAA.** He presents DOOM's TAA as clearly superior to FXAA, especially because it removes **specular aliasing** ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_40_taa_mb)). TI says specular aliasing must be solved at the source, never by TAA. He also recommends UE 4.19+ **temporal upscaling** for dynamic resolution ([UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_dynres)), which TI calls the opposite of optimization.
- **Full prepasses.** He presents DXHR's full normal + depth prepass and DOOM's full depth prepass with EQUAL testing as clean "zero overdraw" designs ([DXHR](https://www.adriancourreges.com/blog/2015/03/10/deus-ex-human-revolution-graphics-study/#a_overview_opaque)). TI warns against full prepasses over about 1 ms and against pixel-shader outputs (normals, velocity) in the prepass. DXHR writes normals and DOOM writes dynamic velocity there. He reports no costs, so the two can't be reconciled numerically.
- **Clustered / Forward+.** He presents clustered forward as faster than deferred ([DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_21_cluster)). TI measured clustered/tiled lighting as slower per light-pixel than stencil volumes, but also calls Forward+ underrated.
- **UE SSAO.** He calls UE4's SSAO "well optimized" and usually fast, apart from the large-radius cache problem and noise without TAA ([UE4 post-effects](https://www.adriancourreges.com/blog/2018/12/02/ue4-optimized-post-effects/#ue4_ssao)). TI calls UE's SSAO "terribly incompetent". *(Inference: TI is talking about UE5-era defaults.)*
- **Film grain, lens dirt, flares.** He describes these neutrally or with mild amusement (MGS V's "too many lens flares" joke; DOOM's "subtle" grain) ([MGS V](https://www.adriancourreges.com/blog/2017/12/15/mgs-v-graphics-study/#40_dirt_progress), [DOOM](https://www.adriancourreges.com/blog/2016/09/09/doom-2016-graphics-study/#a_51_grain)). TI treats heavy lens effects as "tryhard".
- **Tonemappers.** He documents Hable/Uncharted 2 in GTA V and DOOM without judging it; TI's companion doc doesn't rate Hable. Neither discusses ACES or GT.
- **DOF quality.** Courrèges cares about bokeh correctness and bleed handling, and calls DOOM's approach among the best. TI asks for cheap, conservative DOF with a toggle. Their goals differ but don't contradict.
- **Method.** TI's analysis is built on per-pass millisecond costs, pixel counts and quad overdraw. Courrèges' studies are structural: formats, orders, techniques, with almost no timings. So his material can confirm *what* an engine does, as with Fox Engine, but not TI's cost claims.

---

*Sources: the nine posts in the table above, read in full on 2026-12-18. The compilation post was used only as an index of Courrèges' own studies.*
