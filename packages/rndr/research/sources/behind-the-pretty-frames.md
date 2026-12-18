# Muhammad A. Moniem — "Behind the Pretty Frames", Phase by Phase

A synthesis of every post in Muhammad A. Moniem's *Behind the Pretty Frames* blog series on [mamoniem.com](https://mamoniem.com/category/behind-the-pretty-frames/), written in my own words. It follows the structure of the companion document [RENDERING-PHILOSOPHY.md](../RENDERING-PHILOSOPHY.md) (Threat Interactive) so the two can be read side by side.

## 0. The source

**What it is.** Moniem is a game-engine and graphics programmer. He mentions Ubisoft Vulkan backend work and his own hobby engine, "Mirage". In each post he takes one shipped PC game and walks through a captured frame, pass by pass. For every pass he lists the render targets and their formats, the input textures, the constant-buffer fields, and what each step contributes. He adds his own commentary on what he likes and what looks wasteful.

The posts are very long: each covers 50–200 KB of text and hundreds to thousands of screenshots. He takes captures on his own PC and usually does not name the capture tool. Diablo IV is the exception: he describes fighting RenderDoc detection there.

**Posts covered (all 7 in the series):**

| Game | Engine | Post date | Capture setup | Link |
|---|---|---|---|---|
| God of War (2018, PC 2022) | Santa Monica in-house | 2022-01-15 | D3D11, 1920×1200 Ultra, RTX 3070/3080 | [God of War][gow] |
| Elden Ring | FromSoftware in-house | 2022-05-25 | D3D12, 1080p Max, RTX 3080 | [Elden Ring][er] |
| Resident Evil (mainly RE2 Remake, 2022 D3D12 update; RE3/Village for comparison) | RE Engine | 2022-07-20 | D3D12, 4K output / 2953×1661 render res, RT off | [Resident Evil][re] |
| Death Stranding | Decima | 2022-11-30 | D3D12, mostly 1080p SDR | [Death Stranding][ds] |
| Diablo IV | Blizzard "Fenris" / "Prism" renderer | 2023-06-28 | D3D12, 4K (plus a 1920×1200 PC) | [Diablo IV][d4] |
| Detroit: Become Human | Quantic Dream Engine | 2024-11-27 | Vulkan 1.1, 4K default settings, RTX 3080 | [Detroit][dbh] |
| PRAGMATA (Steam demo) | RE Engine | 2026-04-08 | D3D12 SM 6.8, 4K max, no upscaling or frame gen, RTX 5070 Ti | [PRAGMATA][prg] |

The blog has an older frame study, "Breaking down the rats of A Plague Tale". It is not part of the series and is not covered here.

**Caveats.**
- **No millisecond costs.** None of the posts gives per-pass GPU timings. The "numbers" are resolutions, formats, mip counts, dispatch sizes, draw counts and array caps. This is the largest methodological difference from Threat Interactive, whose whole argument rests on per-pass milliseconds (see §6).
- **Unfinished sections.** Several sections are stubs marked TODO or WIP:
  - God of War: motion vectors, lighting, SSAO, TAA and emissive. The author says he was later "not allowed" to continue.
  - Elden Ring: volumetrics and compute shadows.
  - Resident Evil: volumetric fog and some particle sections.
  - Death Stranding: occlusion capture, local and direct lights, water and volumetric clouds.
  - PRAGMATA: SSAO and volumetric fog. Its volumetric captures were corrupted.
- **Interpretation.** Moniem repeatedly says his readings are reverse-engineered guesses, not studio documentation.
- **What's mine.** Anything below marked *(inference)* is my reading, not his.
- **Scope.** These are PC ports captured on high-end NVIDIA hardware at the author's chosen settings. They are not console frames.

[gow]: https://mamoniem.com/behind-the-pretty-frames-god-of-war/
[er]: https://mamoniem.com/behind-the-pretty-frames-elden-ring/
[re]: https://mamoniem.com/behind-the-pretty-frames-resident-evil/
[ds]: https://mamoniem.com/behind-the-pretty-frames-death-stranding/
[d4]: https://mamoniem.com/behind-the-pretty-frames-diablo-iv/
[dbh]: https://mamoniem.com/behind-the-pretty-frames-detroit-become-human/
[prg]: https://mamoniem.com/behind-the-pretty-frames-pragmata/

---

## 1. Recurring themes and the author's perspective

He is an engine programmer reading other engines, not a performance critic. His judgments are about **structure, data layout and wasted work**, not about frame time. The themes below recur across posts.

**"Process What You Need Only".** He coins the acronym *PWYNO* in the RE post. His highest praise goes to engines that drop a pass from the frame graph when it has nothing to do:
- RE skips DOF, lens flares, SSR and exposure histograms when they aren't needed ([Resident Evil][re]).
- Diablo IV skips DOF in gameplay ([Diablo IV][d4]).
- Death Stranding binds a 4×4 black reflection texture in many cinematics ([Death Stranding][ds]).

His most frequent criticism is the opposite case, work that runs and produces nothing:
- Elden Ring runs its full DOF chain on an all-zero CoC in gameplay, a light-shaft pass that outputs black, and builds a 3D LUT every frame ([Elden Ring][er]).
- Diablo IV runs bloom, SSS and ground fog with empty results ([Diablo IV][d4]).
- Detroit simulates rain and caustics indoors and on menus, and decodes video for unseen TVs ([Detroit][dbh]).
- RE runs its whole deferred graph under splash screens and intro movies ([Resident Evil][re]).
- PRAGMATA always runs its lens-flare composite, even when the flare image is empty ([PRAGMATA][prg]).

**Pack tightly, never ship dead channels or dead targets.** He describes himself as belonging to the "pack and reduce as much as possible" school.
- **Praise:** RE's small G-buffer, in which every channel has a job ([Resident Evil][re]), and Diablo IV's fully used G-buffer ([Diablo IV][d4]).
- **Criticism:**
  - Elden Ring keeps permanently black "floating" render targets and an unused white alpha channel ([Elden Ring][er]).
  - God of War stores gloss in a 4-channel texture when it could have gone into AO's alpha, and paints snow into an RGBA16F target where only R is used ([God of War][gow]).
  - Death Stranding duplicates linear depth into its AO target ([Death Stranding][ds]).
  - RE's HBAO+ uses 16-slice intermediates of which only slice 0 is read ([Resident Evil][re]).

**Compute is good.** Every post opens with a "Compute" section and grades the game on it. He jokingly awards a "compute meme" to God of War, RE and Death Stranding ([God of War][gow], [Resident Evil][re], [Death Stranding][ds]).
- He laments Elden Ring doing SSAO and post in fragment shaders ([Elden Ring][er]).
- In Detroit he says he would do everything in compute if he could ([Detroit][dbh]).

**Neatness as a proxy for quality.** Several smaller habits recur:
- A running "Alignment!!!" gag about badly laid-out constant buffers ([Elden Ring][er]).
- Complaints about too many vertex layouts in RE and Death Stranding, and praise when PRAGMATA cut them down ([Resident Evil][re], [Death Stranding][ds], [PRAGMATA][prg]).
- He wants a single project-wide clear colour so debugging is unambiguous ([Death Stranding][ds]).
- He likes texture arrays over loose bindings ([Death Stranding][ds], [Resident Evil][re]).
- He likes 1×1 placeholder textures over full-size black ones ([Death Stranding][ds]).
- He likes one oversized full-screen triangle over a two-triangle quad ([Resident Evil][re], [God of War][gow], [Death Stranding][ds]).

**Bake what is static.** He criticizes work that could have been done offline:
- Elden Ring converts a 2D LUT strip into a 3D LUT every frame ([Elden Ring][er]).
- Death Stranding re-encodes a BC6 cubemap to RGBA16F at runtime ([Death Stranding][ds]).

At the same time he is *disappointed* when GI is baked-only (God of War, compared with The Division or AC Origins) ([God of War][gow]).

**Scope discipline over feature-chasing.** Diablo IV is his model of a team that "achieved more with less": no gameplay volumetric clouds, simple fur and water, and trickery where the camera allows it, such as the Act II portal lit by negative lights ([Diablo IV][d4]).

**Anti-TAA as a player, pragmatic as an analyst.**
- In the Detroit post he writes a "personal opinion" aside. He dislikes TAA being called the industry standard and would rather play with aliasing than with blur and ghosting. He tells developers to avoid TAA unless they can afford to make it nearly perfect, and says temporal methods are fine in general but AA is a poor use for them ([Detroit][dbh]).
- He always plays at native resolution, and for PRAGMATA turned off upscaling, dynamic resolution, frame generation and Reflex as things that spoil the image ([PRAGMATA][prg], [Diablo IV][d4]).
- Yet in most posts he simply documents temporal dependencies without condemning them. He nicknames Elden Ring the "Temporal Ring" ([Elden Ring][er]), calls RE's FXAA+TAA high quality ([PRAGMATA][prg]), and says Diablo IV's DLSS is close to native ([Diablo IV][d4]).

**Credit and ethics.**
- He objects when techniques are presented as new without credit. His example is BioWare's Veilguard hair write-up, which he says does not credit Detroit's earlier talk ([Detroit][dbh]).
- He includes an ethics note on reverse engineering ([Diablo IV][d4]).

**Engine taste.**
- He lists Decima, RAGE, Northlight, Frostbite, Snowdrop and similar as engines he finds interesting, and says Unreal never will be ([Death Stranding][ds]).
- He calls RE Engine heavily CryEngine-3-inspired but lighter and better ([Resident Evil][re]), and in PRAGMATA one of the best modern engines ([PRAGMATA][prg]).
- On the API: "it isn't a contest of features." He scolds Elden Ring for using D3D12 as if it were D3D11 ([Elden Ring][er]), but says Diablo IV's plain D3D12 is fine because it delivers ([Diablo IV][d4]).

---

## 2. Frame structure, budgets, clears and copies

**Frame-level observations** (none of them in milliseconds):

- **Elden Ring.** In the capture timeline, GPU work only starts in the last quarter of the frame. Each frame opens with about 25k descriptor copy and constant-buffer-view creation calls. He blames a CPU stall and links it to the game's stutter, arguing that a different frame architecture would run much faster ([Elden Ring][er]).
- **RE.** A lighter version of the same pattern: up to about 3.5k descriptor and view calls per frame ([Resident Evil][re]).
- **God of War.** About 19,219 events per frame. Double-buffered D3D11 with an R10G10B10A2 FLIP_DISCARD swapchain and tearing allowed ([God of War][gow]).
- **Detroit.** 4K at 30 fps by default; he thinks 60 fps on PC is reachable with optimization ([Detroit][dbh]).
- **Death Stranding.** He notes that Decima's frame order has barely changed since Killzone: volume-light prep, then deferred, then shadow passes, then sun/moon, then volumetrics ([Death Stranding][ds]).
- **Diablo IV.** The post's table of contents *is* the frame order ([Diablo IV][d4]).

**Clears.**
- **His own rule:** don't clear offscreen targets you will fully overwrite. Clear a target just before it is written, never everything at frame start. Diablo IV does the latter-style "clear right before write", which he approves of ([Diablo IV][d4], [Death Stranding][ds]).
- **Death Stranding** has so many Copy & Clear passes that, for the first time in the series, he lists them all. He questions the practice and notes clears to black, white, dark grey and once green ([Death Stranding][ds]).
- **Detroit:**
  - It "clears" mostly by drawing a black full-screen triangle into a bound target. He likes the bind-once, keep-refilling approach.
  - It clears shadow-atlas regions by drawing a depth-0 triangle with viewport and scissor set to each light's rect. Because only this frame's rects are cleared, stale shadows from earlier frames and even earlier levels pile up in the atlas ([Detroit][dbh]).
- **RE** runs a "Fast Clear/Copy" compute at frame start. It copies from one persistent buffer of about 33.5 MB, which he reads as cross-frame data ([Resident Evil][re]).

**History copies.**
- **Elden Ring** copies the previous frame's G-buffer targets forward every frame, which is the basis of the "Temporal Ring" nickname ([Elden Ring][er]).
- **Detroit** copies previous rain, caustics, TAA edges and motion vectors into history targets at frame start ([Detroit][dbh]).
- **Death Stranding** copies accumulating state (snow deformation, weather) into buffers at frame end and turns them back into render targets the next frame ([Death Stranding][ds]).

---

## 3. Phase by phase

### 3.1 Compute usage and GPU-driven work

| Game | What compute does | GPU-driven? |
|---|---|---|
| God of War | Frame *begins* with a wind-simulation compute (32×32×16 RGBA16F velocity volume, 64×32×64 RGB10A2 turbulence; 1 texel = 1 m³). Every downstream system reads it: hair, particles, foliage, cloth, audio, gameplay. Also GPU particles (up to 5,000 emission jobs), snow height conversion, motion vectors, Deferred+ and Forward+ light compute, GI and TAA ([God of War][gow]) | Particles drawn with DrawIndexedInstancedIndirect; nothing else described |
| Elden Ring | Depth downsample to a 120×68 tile min/max, cubemap "generation" (actually copying pre-baked probes, ping-ponging with graphics per probe), tiled light culling (1024 point + 1024 spot), per-frame LUT build. He laments that post and SSAO are fragment work ([Elden Ring][er]) | No |
| RE (RE2) | Skinning with blend shapes and normal recalculation, GPU particle simulation (vector fields, vortex turbulence), cluster light culling, exposure histogram, mini-cluster frustum culling, instance compaction, SSS, velocity fill, Hi-Z, AO, GI, SSR, deinterlace, motion blur, DOF, FSR, CAS ([Resident Evil][re]) | **Yes**: compute cluster culling, then a tiny occluder raster test, then instance and mini-cluster compaction, then DrawIndirect argument fill, then ExecuteIndirect. Shadows are also drawn indirectly |
| Death Stranding | About 23 dispatches: streaming tile clustering, streaming priority and activation, world-probe copies, particle update, force fields baked to 3D textures, colour-grading LUT blend (16 layers), snow interaction, sky-dome irradiance, weather, occlusion, shadow-caster heightfield, cloud rendering, volumetric light, cubemap rebuild, reflection colour/gloss, luminance ([Death Stranding][ds]) | Streaming and visibility are decided in compute. The occlusion input is usually a black 1×1 in gameplay *(inference: occlusion culling effectively idle in gameplay)* |
| Diablo IV | Only skinning and volumetric fog inscattering. He still approves for a scalable game ([Diablo IV][d4]) | Not described |
| Detroit | Bink video decode, skinning copy, SH volume blend, light clustering (one dispatch per light type), rain flow, caustic mips, depth downsample, HBAO, clustered shading pieces, footsteps, volumetrics, SSR, exposure, TAA, motion blur, DOF, SAT bloom, grading, object picking ([Detroit][dbh]) | Bindless (descriptor indexing) and vertex pulling from storage buffers. Indirect draws only for lens flares. No GPU culling |
| PRAGMATA | Busy all frame: cloth, pre-transform skinning, strand hair simulation, global SDF update (128×64×520 R16F), instance culling against SDF AABBs, meshlet culling and sorting, visibility buffer, light culling, histogram, SSS, shadow-caster culling and shrink, volumetric fog, RT payload and denoise, strand hair rendering, motion blur, DOF, CAS, GUI composite ([PRAGMATA][prg]) | **Yes**: meshlets, instance and occlusion culling, indirect draws, a Hi-Z plus "Depth Visibility Buffer", and a material-ID plus visibility-buffer input to the G-buffer pass |

**Async compute** is not explicitly analysed in any post.

### 3.2 Depth prepass, visibility and culling

**God of War**
- A plain depth-only pass of all geometry into D24S8; "nothing fancy". Particles are excluded.
- No occlusion culling is discussed.
- Atreus is rendered even when off-screen ([God of War][gow]).

**Elden Ring**
- No explicit Z-prepass is described.
- There is no evident occlusion culling: more than 60 footstep decals are drawn behind distant trees.
- Depth is downsampled to 960×540, and that half-res depth feeds most effects ([Elden Ring][er]).

**RE2**
- No full-resolution prepass. *(Inference: the G-buffer pass writes depth itself.)*
- Instead it uses a 128×64, 4×MSAA depth-only "occluder" raster. Walls and shelves occlude; doors don't.
- Surviving AABBs are tested against it. The 4 MSAA samples hold slightly offset values, which he reads as accumulation from earlier frames.
- He describes it as a hybrid of coverage-buffer, depth-tile and Hi-Z culling, and calls it another CryEngine inspiration ([Resident Evil][re]).

**Death Stranding**
- 2–4 depth-only passes into D32S8, usually 3, covering only *some* meshes: mostly force-field-deformed hair, grass and branches. A "Vertex Adjustment" compute sometimes runs between them.
- The remaining depth, including character bodies, is written during the colour passes.
- He finds this split senseless. A depth pass should either feed shadows or produce the full depth; otherwise write depth with colour as RE does.
- He also finds weak occlusion culling despite Decima's culling reputation:
  - foliage of every size is shaded behind other geometry;
  - skin under clothing and blankets is fully shaded ([Death Stranding][ds]).

**Diablo IV**
- A Z-prepass exists alongside the direct-shadow passes but is not detailed ([Diablo IV][d4]).

**Detroit** — a three-part prepass:
1. Static opaque geometry (about 80%): vertex shader only, position-only vertex stream, backface culled. He praises this as granular optimization.
2. Skinned and moving geometry (about 15%): adds depth and writes 4K RG16F motion vectors from a fragment shader.
3. Alpha-tested geometry (about 5%, mostly hair), after a hair-accumulation step.

He still counts this as a "full" prepass. It feeds hair, HBAO, shadow partitioning, SSR, clustering and decals.

Culling is his strongest criticism of Detroit:
- outside Todd's house, the entire interior is drawn, including a fully detailed A-posed character, along with distant bridge details;
- these hidden objects also go through shadows and forward shading;
- eye-shadow meshes are drawn for characters facing away ([Detroit][dbh]).

**PRAGMATA**
- Compute Hi-Z (128×64) and a 1080p R32_UINT depth visibility buffer.
- Then a 4K D32S8 Z-prepass, "nothing fancy".
- Then a G-buffer pass that reads a 4K R16 material-ID target and a 4K R32G32_UINT visibility buffer.

*(Inference: a hybrid visibility-buffer deferred path. The post does not explain how shading uses it.)* ([PRAGMATA][prg])

### 3.3 Geometry, vertex formats and LOD

**Vertex formats.** Every post catalogues vertex layouts.

| Game | Layout notes |
|---|---|
| RE2 | Standard: R32G32B32 position, RGBA8_SNORM normal and tangent, two RG16F UVs. Skinned heads carry two index and two weight streams (8 influences). GPU-skinned parts carry two position streams *(inference: current and previous, for velocity)* ([Resident Evil][re]) |
| Death Stranding | Skinned flesh uses full float32 normals and float4 tangents plus 8 bone influences. Terrain layouts get progressively thinner, down to position-only. Grass and rocks use half-float positions ([Death Stranding][ds]) |
| Detroit | Positions (float3) and normals (packed int) are *pulled* from bindless storage buffers, so the input layout often holds only a UV ([Detroit][dbh]) |
| PRAGMATA | Far fewer variants than the RE remakes. Bone indices packed in R10G10B10A2_UINT ([PRAGMATA][prg]) |

- **His position:** specialisation is good, but too many layouts are error-prone ([Elden Ring][er], [Resident Evil][re]).

**LOD.**
- **Elden Ring** has two levels at most, no impostors, and many meshes with none at all. A ruin mesh is the same 2,693 vertices up close and half a kilometre away. He blames the asset pipeline and a likely shortage of technical artists ([Elden Ring][er]).
- **Diablo IV** shows almost no popping or fading, which he praises ([Diablo IV][d4]).
- **Detroit** is missing LODs, and its LODs drop eye-shadow meshes inconsistently ([Detroit][dbh]).

**Texture resolution.** He likes normal and property maps at half the base-colour resolution (Elden Ring, Detroit) ([Elden Ring][er], [Detroit][dbh]).

**Deformable ground.**
- **God of War snow:**
  - Squashed spheres at Kratos's feet are painted into a 384² target.
  - A compute pass converts that into a 1024² height map.
  - The height map is projected onto a per-area snow mesh.
  - Captures suggest adaptive tessellation, but the runtime topology never changes.
  - He concludes the real secret is screen-space parallax ([God of War][gow]).
- **Death Stranding snow and mud:**
  - A 1024² top-down depth render of low-LOD Sam and vehicles, run every frame, even in the jungle.
  - A compute pass with temporal filtering updates an R8 deformation map.
  - The tessellated terrain vertex shader reads it ([Death Stranding][ds]).
- **Diablo IV** stamps capsules into a 512² R16 terrain target, then blurs it; wetness is stamped into a 2048² R8 target ([Diablo IV][d4]).

**Animation tricks.**
- **Elden Ring** drives all ambient animation (flags, birds, cloth) with vertex-animation textures ([Elden Ring][er]).
- **Death Stranding** has auto-generated UVs, which he calls a strange choice that produces more seams ([Death Stranding][ds]).

### 3.4 G-buffer and packing (exact formats)

| Game | Targets |
|---|---|
| **RE2** ([Resident Evil][re]) | Colour RGBA8_SRGB (RGB base colour, A metallic) · Normal R10G10B10A2 (RG two-component normal, B roughness, A misc) · "Modified" R11G11B10F (tracks frame-to-frame change; he guesses it lets pixels skip work) · "VxyAoSss" RGBA16_SNORM (RG velocity, B AO, A SSS mask) · D32S8. Separate SubSurfaceParam R32_UINT. He calls it small, well planned and fully used |
| **PRAGMATA** ([PRAGMATA][prg]) | Same RE family: "Modified" R10G10B10A2 (A mask) · Emissive R11G11B10F (sky/IBL also adds here) · Colour+Metallic RGBA8_SRGB · Normal RG + Roughness + Misc R10G10B10A2 · Velocity XY + AO + SSS mask RGBA16_SNORM · D32S8. Hair is not in the G-buffer |
| **Death Stranding** ([Death Stranding][ds]) | Albedo RGBA8_SRGB · Emissive R11G11B10F (mostly empty) · Normal RG16_UNORM · "MotionRoughness" RGBA16F · Reflectance RGBA8 · D32S8. Plus a separate half-res RG16F motion-vector texture drawn per moving object. Verdict: "nothing very fancy" |
| **Elden Ring** ([Elden Ring][er]) | Colour RGBA8 · Normal R10G10B10A2 · "Surface" RGBA8 (RG metallic/roughness, **B = resolved sun shadow**, A unused white) · Emissive RGBA16F · velocity RG16F + R8 stencil · D32S8. Usually two extra full-screen targets that are just black. Criticised as poorly packed |
| **Diablo IV** ([Diablo IV][d4]) | Base colour BGRA8_SRGB (A emissive) · Normal RGB10A2 (A SSS/hair mask) · Properties BGRA8 (R roughness, G metallic, B baked AO later multiplied by SSAO, A SSS/hair/fur mask) · "Positions" BGRA8 *(inference: some delta or encoded data; TAA, SSR and DOF read "Positions Delta")* · D24S8. Praised: no wasted channel |
| **God of War** ([God of War][gow]) | 5 targets + D24S8, specular/gloss workflow. Formats not given. Contents (from previous-frame inputs to particles): linear depth, base colour, normals, AO+metal+gloss, emissive+scatter |
| **Detroit** ([Detroit][dbh]) | **No G-buffer**: clustered forward. The forward pass writes Colour RGBA16F, packed Normal+Roughness R32_UINT (for SSR), GI-specular BGRA8_SRGB, TAA flags R8, an interior/exterior zone-ID R8, D32S8, and RG16F motion vectors from the prepass |

**Decals.**
- **RE** draws flat G-buffer decal quads plus cube-projected volume decals. Blood and footprints take just two draws, which he contrasts favourably with Elden Ring ([Resident Evil][re]).
- **Elden Ring** projects decals through deformed "top-cut prism" boxes so one blood mask stretches differently each time; he calls this brilliant. Still, decals are not cheap there, and there is a single footstep texture for the whole game ([Elden Ring][er]).
- **God of War** projects every decal with a cube, one by one. Deer prints are instanced but the more numerous player footprints are not ([God of War][gow]).
- **Death Stranding** draws emissives, then decals, then emissive decals at the end of the G-buffer ([Death Stranding][ds]).
- **Detroit** holds decals in 3 arrays of 819 entries each ([Detroit][dbh]).

**Material textures.**
- He praises BC4 for single-channel data (God of War eye opacity, grayscale UI) ([God of War][gow]).
- He praises texture arrays for animated wet normals in RE ([Resident Evil][re]).
- He judges that Death Stranding "could do better" with its PBR texture packing, citing Sam's hoodie, which uses about 7 textures ([Death Stranding][ds]).
- Detroit's layered materials can use about 17 textures, as on Markus's jacket ([Detroit][dbh]).

### 3.5 Lighting and BRDF

**Light architecture by game:**

| Game | Architecture |
|---|---|
| RE2 | **Clustered deferred.** He links the choice to room-to-room level design, consistency across console generations and PSVR framerates. Lighting uses a 32×80×32 R32_UINT light-culling volume, then one full-screen pixel shader writes separate diffuse and specular R11G11B10F targets, reading IES profiles, an ambient BRDF LUT, and static plus dynamic shadow maps ([Resident Evil][re]) |
| PRAGMATA | Same family. Adds LTC area lights, a global SDF input, blue noise, and separate diffuse, specular and final steps ([PRAGMATA][prg]) |
| Elden Ring | Compute tiled light culling on a 120×68 depth-tile mask *(inference: slice parameters suggest 2.5D/clustered)*. An ambient/IBL pass writes irradiance and specular accumulation targets. A "Put All Together" fragment pass resolves everything ([Elden Ring][er]) |
| Diablo IV | Classic deferred in RGBA16F. Order: IBL box probe → IBL irradiance from 25×25×15 3D textures → emissive → one or two directional lights with cascades → per-light "GBuffer lights" drawn as volumes. The Act II portal uses about 14 lights, some subtractive ([Diablo IV][d4]) |
| Death Stranding | Deferred local lights interleaved between shadow passes (he wonders if that was a failed threading idea). Tiled or clustered culling is not mentioned. One directional light. A large "Diffuse Light" resolve binds every ambient input individually ([Death Stranding][ds]) |
| Detroit | **Clustered forward.** Log-depth 3D clusters, compute `atomicAdd` light lists, 512 lights max, one dispatch per light type, directional lights unclustered *(inference: a hierarchical cluster grid, from per-mip cell sizes)*. He thinks clustered forward is the right scalable choice and tried it in Mirage ([Detroit][dbh]) |
| God of War | "Deferred+" light compute followed by a "Forward+" compute. Not detailed ([God of War][gow]) |

**BRDF.** The posts say almost nothing about BRDF models. The specific evidence:
- LTC GGX tables for Death Stranding's eyes ([Death Stranding][ds]).
- LTC area lights in PRAGMATA ([PRAGMATA][prg]).
- God of War's specular/gloss workflow ([God of War][gow]).
- Ambient BRDF LUTs in several games.

He never critiques diffuse models (Lambert or otherwise). This is a notable silence compared with Threat Interactive.

**Subsurface scattering.**
- **Detroit:** Jimenez-style separable SSS, stencil-masked, with blue-noise jitter. The skin pass writes "Diffuse + H-pass" directly, and a vertical pass and composite follow. He calls it very faithful to the original technique and says it is subtle but impactful ([Detroit][dbh]).
- **RE:** "FastScreenSpaceSubsurfaceScattering" in compute writes the mask, and an apply step after lighting blurs diffuse and composites specular ([Resident Evil][re]).
- **Death Stranding:** per-mesh SSS draws. The baby, BB, gets a 1×1 black mask rather than a full-size black texture, which he praises. Skin hidden under clothing is shaded anyway, and skin sometimes reads as waxy ([Death Stranding][ds]).
- **Diablo IV:** two full-resolution RGBA16F blur passes. The mask is blocky and covers whole heads, so eyes and blood get blurred. There is no translucency. He says Blizzard's blog oversold it, and the passes still run in gameplay with near-empty masks ([Diablo IV][d4]).

**Eyes.**
- **Death Stranding:** one draw per pair of eyes, then a separate eye-shadow and tears pass that uses **per-eye-pair scissor rects**. He calls the scissor trick brilliant and says he hasn't seen it elsewhere ([Death Stranding][ds]).
- **Detroit:** a near-spherical shell mesh over each eye, with a radial-gradient texture, drawn into a full-res R8 eye-shadow target. Removing it visibly flattens the eyes ([Detroit][dbh]).

### 3.6 Shadows

| Game | Shadow setup |
|---|---|
| God of War | Not covered ([God of War][gow]) |
| Elden Ring | Sun only: 6–14+ depth passes into 5 cascades in an 8192×4096 R16 atlas, even underground. The result is resolved into the G-buffer "Surface" B channel and then composited with SSAO into a shadow mask ([Elden Ring][er]) |
| RE2 | Indirect-drawn depth into a **2048² × 32-slice R32 texture array** rather than an atlas; he likes it as organised and easy to debug. Lighting reads a separate static shadow map *(inference: static caching)* and variance fields *(inference: VSM-style filtering)*. Usually one shadow pass in gameplay; he considers extra passes in cinematics unnecessary ([Resident Evil][re]) |
| PRAGMATA | Same array (8–15 of 32 layers used), a 512²×128 static shadow map, a compute "shrink" to half resolution for volumetrics, 64×64×33 shadow-occlusion volumes, and blue noise in shadows. Cinematics draw behind-camera objects into the maps ([PRAGMATA][prg]) |
| Death Stranding | About 10 depth passes in gameplay, up to about 15 in cinematics, 2048² and 1024² R32. Work bounces between 3+ maps rather than finishing one map at a time. In realtime cinematics, finished maps are downscaled into a single 2048×1024 atlas. A compute pass builds a long-distance sun-shadow heightfield, and the eye shader receives a long-distance sun shadow and a "compartment" map ([Death Stranding][ds]) |
| Diablo IV | Typically 4 directional maps (3072² ×2, 2048² ×2, D32). Point lights convert a 512² shadow cube to a **VSM** cube with a mip chain, 48 sequential draws. Spot lights have their own maps ([Diablo IV][d4]) |
| Detroit | Top-down "sky visibility" depth atlases (two 1024² splits) for rain, snow, footsteps and volumetrics. A 5-split directional CSM of about 1460² per split in D16, one split dedicated to characters. An 8192² point-light atlas of 256² tiles, usually more than half empty. An 11468² spot atlas with large "close-up" regions for cinematic faces ([Detroit][dbh]) |

### 3.7 Global illumination, sky and atmosphere

**GI** is baked or probe-based in every game except PRAGMATA's ray tracing:

- **God of War:** baked SH volumes in RGBA16F (sky, bounce and blur terms). The shader reserves 4 volumes and usually 2 are active. He is disappointed it isn't dynamic, contrasting The Division and AC Origins ([God of War][gow]).
- **Elden Ring:** baked BC7 3D irradiance volumes of 20–144 slices plus pre-baked cubemaps. Cinematics use the same resolutions ([Elden Ring][er]).
- **RE2:** a compute indirect-illumination pass with tetrahedral probe interpolation, sparse probe lists and a 128-slice IBL cubemap array of which only about 20 are used, which he criticises. It writes packed R32_UINT diffuse and specular GI ([Resident Evil][re]).
- **Death Stranding:** offline "IV" textures (terrain coverage, height, sky visibility, and "Aleph" and "Axis" maps), 12 local cubemaps and sky-dome irradiance.
  - He hedges that "Aleph" may be the Yee et al. 2001 perceptual error-tolerance map, used to guide irradiance-cache accuracy.
  - He criticises binding dozens of individual textures instead of arrays, and repeating the same cubemap across empty slots ([Death Stranding][ds]).
- **Detroit:** offline-baked SH light-propagation volumes, three RGBA16F 3D textures blended in compute only when 2+ volumes overlap (e.g. curtains opening). Specular comes from 128 box-projected baked cubemaps, never captured at runtime ([Detroit][dbh]).
- **Diablo IV:** IBL box probes plus irradiance volumes ([Diablo IV][d4]).
- **PRAGMATA:** hardware ray tracing with half- and quarter-res diffuse and specular, SH, variance and ray-direction history. *(Inference: an SVGF/à-trous-style wavelet denoiser, replacing RE's SSR.)* He calls BVH management good "to a certain degree" ([PRAGMATA][prg]).

**Sky.**
- **God of War:** a hemisphere with a 4096² BC6 texture. The cloud-flow mask is always 1×1 *(his inference: abandoned feature)* ([God of War][gow]).
- **Elden Ring:** a sky dome mesh, a layered cloud dome for parallax, and a dense "atmospheric terrain" mesh that is almost never visible ([Elden Ring][er]).
- **RE:** a single far-plane quad for the sky, which he finds bizarre ([Resident Evil][re]).
- **Death Stranding:** precomputed-atmosphere scattering, sky-dome irradiance and Horizon-style raymarched volumetric clouds; the clouds section is unfinished ([Death Stranding][ds]).
- **Diablo IV:** fragment-shader volumetric clouds raymarched at quarter resolution with temporal reprojection, used in cinematics only ([Diablo IV][d4]).

**Volumetric fog.**
- **Detroit:** Frostbite-style froxels, 240×135×64 at 4K (16-pixel tiles), with temporal reprojection. He contrasts it with Death Stranding's 240×135×48 at 1080p ([Detroit][dbh], [Death Stranding][ds]).
- **Diablo IV:** a 240×135×96 froxel volume plus a ground-fog pass. The ground-fog pass runs even when it outputs black ([Diablo IV][d4]).

### 3.8 Ambient occlusion

**HBAO-class.**
- **Detroit:**
  - Method: Frostbite 2012 "stable SSAO with selective temporal filtering".
  - Sampling: a min-depth mip (which relies on last frame's stale mip 1) and blue noise.
  - Stability: a 480×270 stable/unstable classification mask is dilated, followed by a "grainy" edge-aware blur.
  - He finds AO contributes very little on characters ([Detroit][dbh]).
- **RE HBAO+:** 16 deinterleaved quarter-res slices, then reinterleave and blur. The intermediates are wasteful: 16-slice RG16 targets of which only slice 0 and R are used ([Resident Evil][re]).

**SAO / SSAO.**
- **RE default SSAO:** compute, half resolution, compressed depth and normals, few samples plus a blur. He agrees that this is cheaper than doubling the samples ([Resident Evil][re]).
- **RE also offers AMD CACAO** with importance maps and 9 steps. Whatever the method, the result always lands in the same G-buffer channel, which he praises as consistent ([Resident Evil][re]).
- **Death Stranding:** half resolution, separable normal-aware blur, then temporal accumulation with a history weight. A redundant "transfer" draw (once with a triangle, once with a quad) wastes microseconds ([Death Stranding][ds]).
- **Elden Ring:** half-res fragment SSAO packed with kernel rotation and a sky mask, temporally blended with the previous frame, then upscaled ([Elden Ring][er]).
- **Diablo IV:** **full 4K** for every step, including its own TAA pass, plus a projected "player AO" contact halo. He criticises the full resolution, contrasting it with Death Stranding's half-res AO ([Diablo IV][d4]).

### 3.9 Reflections

- **RE2:**
  - Method: Hi-Z screen-space cone tracing (Uludag), half resolution, run only in certain areas.
  - Temporal resolve with blend and colour-clamp rates.
  - Fallback: IBL cubemaps ([Resident Evil][re]).
- **Detroit:**
  - Frostbite-style stochastic SSR at half resolution with GGX importance sampling and blue-noise jitter.
  - Reflection motion vectors at the hit point to avoid smearing, temporal reprojection plus a TAA filter, then a bilateral upsample.
  - Fallback: baked cubemaps.
  - He questions a magic dilation constant. He praises the result on rainy streets ([Detroit][dbh]).
- **Death Stranding:**
  - Half-res marching against a min-depth pyramid and the *previous* frame's colour.
  - A blurred quarter-res mip chain, then temporal accumulation.
  - Many cinematics bind a 4×4 black texture instead, which he calls a great performance call ([Death Stranding][ds]).
- **Diablo IV:** half-res SSR → TAA → separable blur → upscale. Simple and effective for its puddles, blood and metal ([Diablo IV][d4]).
- **PRAGMATA:** ray-traced reflections replace SSR ([PRAGMATA][prg]).
- **Elden Ring:** SSR parameters exist, but the post documents no SSR pass ([Elden Ring][er]).

### 3.10 Anti-aliasing and upscaling

| Game | AA / upscaling |
|---|---|
| God of War | Compute TAA. Fields indicate checkerboard phase, half-res TAA, variance clipping, DLSS screen size and unsharp masking *(inference)*. Film grain is applied *after* TAA in the UI pass, so TAA doesn't eat it ([God of War][gow]) |
| Elden Ring | TAA only, with sharpening, sub-pixel feedback and dynamic-resolution fields. "Nothing fancy" ([Elden Ring][er]) |
| RE2 | Default **FXAA+TAA in one pass**, with an effects mask to exclude particles (responsive AA). **FSR 1.0** upscales from 2953×1661 to 4K, which he calls brilliant for FSR1. **CAS** is always dispatched with no toggle, invisible in cinematics and visible in gameplay. Optional **interlaced rendering** at half width with a deinterlace compute pass that uses 2 previous frames. He found Off/FXAA/TAA/SMAA nearly indistinguishable at 4K without zooming, and SMAA well short of the CryEngine original ([Resident Evil][re]) |
| PRAGMATA | Same FXAA+TAA with responsive and opacity-responsive rates, velocity weighting, depth rejection and a clamp window. Local exposure via a bilateral grid *(inference)*. CAS sometimes undoes fine detail ([PRAGMATA][prg]) |
| Death Stranding | Plain TAA inside the HDR output step. FXAA, CAS and DLSS are PC options he ran out of time to cover. The HDR toggle drops internal resolution to 1080p and stays there after toggling off ([Death Stranding][ds]) |
| Diablo IV | TAA or DLSS (mutually exclusive). DLSS internal resolutions at 4K: 720p, 1080p, 2227×1253, 1440p, plus native DLAA. Close to native with some flicker; he still plays native. FSR only offered on AMD. Plus separate TAA passes for SSAO, SSR and DOF, and temporal clouds ([Diablo IV][d4]) |
| Detroit | Compute TAA with a **"contours" edge history** (full-res R16_UINT) to reject ghosting, plus half-res contours fed to motion blur for depth-discontinuity rejection. He calls it one of the best TAAs, more stable than UE4/5, yet still blurry and ghosting (Connor's suit and hands). No MSAA; FXAA exists only as leftover code. CAS at the end ([Detroit][dbh]) |

### 3.11 Transparency, particles, hair and VFX

**Detroit hair accumulation** is the technique he spends the most time on.
- Per pixel, hair is split into an opaque part and a translucent part. The decision comes from quarter-res (960×540) "tweaked alpha" R8 and "opaques" depth targets that also read the previous frame.
- This keeps blended hair to a minimum and avoids fully alpha-tested hair.
- Only main characters' hair materials get it; secondary characters fall back to alpha test.
- The remaining hair, eyelashes and brows are drawn last in the full-res translucency pass ([Detroit][dbh]).

**Death Stranding thin-detail handling.**
- A "Hair Mask" pass re-draws beards, brows, lashes and fine dust into a depth-blend target.
- This thickens thin strands so they survive AA and DOF.
- Every hair also gets a final semi-transparent layer as fake soft self-shadowing ([Death Stranding][ds]).

**RE and PRAGMATA hair.**
- RE2 hair is 2 card layers and is **dithered**, as is some translucency, using a 16×16×64 blue-noise array. TAA hides the dither, which he demonstrates with pre- and post-AA comparisons ([Resident Evil][re]).
- PRAGMATA moves to **strand hair in compute**: Marschner-like parameters, written into a 5-layer 4K OIT buffer (usually 2 layers used), then composited ([PRAGMATA][prg]).

**God of War hair.** Kratos's beard is about 6 shell or card layers, and the deer has about 14 ([God of War][gow]).

**Elden Ring dithering.** An 8×8 dither texture fades foliage, armour, NPCs and other objects ([Elden Ring][er]).

**Translucency resolution.**
- Detroit renders most translucency at full res but distant flares and flipbook smoke and dust at half res. He finds the split odd because half-res dust visibly degrades near the camera. The half-res combine also runs when empty ([Detroit][dbh]).
- Death Stranding puts large VFX (smoke, lens dirt) in a half-res forward buffer ([Death Stranding][ds]).

**Particles.**
- **God of War:** all particles are GPU emitters. Non-emissive ones are drawn at the end of the G-buffer pass, emissive ones late in 3 fixed passes, even in menus ([God of War][gow]).
- **Death Stranding:**
  - The "Scan Terrain" markers are drawn in one instanced draw.
  - Particle systems are shaded like deferred pixels.
  - Thin "strands" around Sam cost the most particle time for a subtle effect.
  - Lens dirt is animated instanced quads, not a texture ([Death Stranding][ds]).
- **Diablo IV:** lens flares and glare are just particles; early billboard particles come in batches of about 21–131 draws ([Diablo IV][d4]).
- **PRAGMATA:** about 16 particle renderer types, drawn onto the lit frame while writing an R8 effects mask that AA later reads ([PRAGMATA][prg]).
- **Flares:**
  - Death Stranding instances identical flares, up to 14 per frame, which he calls brilliant ([Death Stranding][ds]).
  - Detroit sorts flares and draws them with indirect draws ([Detroit][dbh]).
  - RE draws car-headlight flares one by one ([Resident Evil][re]).

**Rain and wetness.**
- **Detroit:** procedural rain ripples, dripples and flow normal maps, plus caustics. The rain simulation is driven by CPU clock time, so after a capture freeze it integrates all the missed time at once and characters look drenched ([Detroit][dbh]).
- **RE:** six wetness maps are always bound but only applied when surfaces are wet ([Resident Evil][re]).

### 3.12 Post-processing

**Tonemapping.**
- **Elden Ring:** Reinhard with a 1024-entry table. He thinks that's fine because the game is selling a mood ([Elden Ring][er]).
- **RE and PRAGMATA:** a toe / linear / knee curve with max-nits, hue preservation and crosstalk *(inference: GT-like, HDR-aware)*. It lives in one "LDR PostProcess With Tonemap" uber-shader that also does film grain, colour correction, levels, vignette (the struct is named after the Japanese word for vignetting), lens distortion, chromatic aberration, radial blur and Panini projection ([Resident Evil][re], [PRAGMATA][prg]).
- **God of War:** fields for local adaptation, curve selection and crosstalk. He points to Lottes and Wronski as the likely inspirations ([God of War][gow]).
- **Detroit:** a single compute pass with per-channel 1D LUTs, lift/gamma/gain and grain ([Detroit][dbh]).

**Exposure.**
- **RE and PRAGMATA:** zone-metered histograms with a vignette-like weight mask ([Resident Evil][re], [PRAGMATA][prg]).
- **Detroit:** artist-set EV100 per area plus adaptation ([Detroit][dbh]).
- **Diablo IV:** downsample straight to 128², then halve repeatedly. He would prefer a mip chain ([Diablo IV][d4]).
- **Death Stranding:** a compute luminance step after bloom ([Death Stranding][ds]).

**Bloom** (he loves bloom):
- **Death Stranding:** temporally accumulated with firefly suppression; he "raises his hat" to it ([Death Stranding][ds]).
- **Detroit:** summed-area-table bloom, which he calls one of the smartest and fastest techniques, though not the prettiest ([Detroit][dbh]).
- **RE "Soft Bloom":** 7 levels down and up, sharing downscaled HDR with DOF in packed R11G11B10. He uses this as an example of two programmers coordinating well ([Resident Evil][re]).
- **PRAGMATA:** a polynomial "Lens Effect" with procedural streaks in cinematics ([PRAGMATA][prg]).
- **Diablo IV:** bloom always runs, even when black ([Diablo IV][d4]).

**DOF** (he adores DOF):
- **Elden Ring:** cinematic-only by design, but the chain still runs in gameplay on a zero CoC. He says the quality "nailed it" ([Elden Ring][er]).
- **RE and PRAGMATA:** tile max → neighbour (near and far packed in R11G11B10, a CryEngine trick) → CoC → blurred image split across R8 and R32_UINT targets → composite. Present only in cinematics ([Resident Evil][re], [PRAGMATA][prg]).
- **Death Stranding:** a 9-pass half-res chain, cinematic-only. The CoC downsampling is inconsistent ([Death Stranding][ds]).
- **Detroit:** CoC erosion is needed because the CoC comes from TAA'd depth. He calls it average ([Detroit][dbh]).
- **Diablo IV:** among the least pretty in AAA, with no bokeh shape and depth-discontinuity artefacts, but it is skipped in gameplay ([Diablo IV][d4]).

**Motion blur.**
- **RE and PRAGMATA:** McGuire-style 32-px tile max and neighbour max *(inference on the name)*. He calls it simple, fast and pretty ([Resident Evil][re], [PRAGMATA][prg]).
- **Detroit:** half-res with depth-discontinuity rejection from TAA contours ([Detroit][dbh]).
- **Death Stranding:** quarter-res vectors with alternating radial blurs ([Death Stranding][ds]).
- **Diablo IV:** absent ([Diablo IV][d4]).

**Lens effects.**
- He notes PRAGMATA's art direction "loves aberration and lens distortion", with no frame free of them, and that some frames looked better *before* post ([PRAGMATA][prg]).
- He thinks RE's boot splashes look better without post ([Resident Evil][re]).
- **Single-pass post stacks:** he prefers the post effects merged into one shader, as in Death Stranding, which binds 4×4 placeholders for absent effects ([Death Stranding][ds]).

**Sharpening.**
- **Forced CAS:** in RE it is always dispatched with no user control ([Resident Evil][re]).
- **Sharpening sometimes negates fine detail** ([PRAGMATA][prg]).

### 3.13 UI

He has a firm preference: **draw the UI straight into the final frame** and skip a separate full-screen UI target.
- **Praised:** God of War, RE and Diablo IV ([God of War][gow], [Resident Evil][re], [Diablo IV][d4]).
- **Criticised:** Elden Ring, whose UI target is fully black but still composited during cinematics ([Elden Ring][er]), and Death Stranding's linear overlay ([Death Stranding][ds]).

Other UI points:
- **Colour adjustment after UI.** He likes RE running output colour adjustment after the UI so gamma applies to it too ([Resident Evil][re]).
- **Grayscale BC4 UI.** He loves God of War's grayscale UI art tinted in the shader ([God of War][gow]).
- **Atlases.** He criticises Death Stranding for not atlasing icons and for drawing its map grid line by line, about 390 lines ([Death Stranding][ds]).
- **HUD masking.** Diablo IV uses HUD elements as a mask so covered pixels are skipped through most of the frame. He loves this but says it is under-used ([Diablo IV][d4]).
- **PRAGMATA's HUD:** it renders its three bottom widgets once into their own targets, then redraws each as a quad 3 times for a ghosting effect. He calls this clever ([PRAGMATA][prg]). *(Inference: this uses a dedicated UI target, the thing he criticised in Elden Ring, but here he doesn't object.)*
- **Detroit's Scaleform UI.** It mixes vector meshes with glyph atlases. He dislikes it but concedes it fits the game ([Detroit][dbh]).

---

## 4. Side-by-side pipelines

| Phase | God of War | Elden Ring | RE2 (RE Engine) | Death Stranding | Diablo IV | Detroit | PRAGMATA (RE Engine) |
|---|---|---|---|---|---|---|---|
| API / res | D3D11, 1200p | D3D12, 1080p | D3D12, 1661p→4K | D3D12, 1080p | D3D12, 4K | Vulkan 1.1, 4K | D3D12 SM 6.8, 4K |
| Renderer | Deferred+ / Forward+ | Deferred, tiled lights | Clustered deferred | Deferred | Deferred, light volumes | Clustered **forward** | Clustered deferred + vis-buffer inputs |
| GPU-driven | Particles only | No | Yes (cluster cull, occluder raster, ExecuteIndirect) | Streaming/vis compute | No | Bindless, vertex pulling | Yes (meshlets, instance/occlusion cull) |
| Prepass | Full depth, D24S8 | None described | None (128×64 occluder) | Partial, deformables only | Z-prepass (undetailed) | 3-part (static VS-only / skinned+MV / alpha) | Full D32S8 + Hi-Z |
| G-buffer | 5 RT, spec/gloss | RGBA8 ×2, RGB10A2, RGBA16F emissive, black spares | RGBA8, RGB10A2, R11G11B10F, RGBA16_SNORM | RGBA8, R11G11B10F, RG16, RGBA16F, RGBA8 | BGRA8 ×3, RGB10A2, D24S8 | n/a (forward MRT) | RGB10A2 ×2, R11G11B10F, RGBA8, RGBA16_SNORM |
| Shadows | — | 5-cascade 8K×4K atlas | 2048²×32 array + static | ~10 maps, cinematic atlas, heightfield | 4 CSM + VSM point cubes | CSM D16 + 8K point + 11K spot atlases | 2048²×32 array + 512²×128 static |
| GI | Baked SH volumes | Baked BC7 volumes + cubemaps | Tetra probes + IBL array | Baked IV/Aleph + 12 cubemaps | IBL + irradiance volumes | Baked SH LPVs + 128 cubemaps | HW RT + denoiser |
| AO | (stub) | Half-res temporal SSAO | HBAO+ / SAO / CACAO | Half-res temporal SSAO | Full-res SSAO + own TAA | HBAO, selective temporal | (stub) |
| Reflections | — | (params only) | Hi-Z cone-traced SSR, half | Half-res, prev-frame colour, temporal | Half-res SSR + TAA | Stochastic SSR, half, temporal | RT |
| AA / upscale | TAA (+ DLSS fields) | TAA | FXAA+TAA, FSR1, CAS, interlaced | TAA (+ FXAA/CAS/DLSS untested) | TAA or DLSS, CAS? | Contour TAA + CAS | FXAA+TAA, CAS |
| Hair | Shell/card layers | Dithered | Cards, blue-noise dither | Hair-mask thickening + translucent layer | — | Quarter-res hair accumulation | Compute strands + OIT |
| Tonemap | Filmic, local adapt. | Reinhard | GT-like curve uber-shader | Single post shader + LUT | Unspecified + LUT | 1D LUTs | GT-like + local exposure |
| Bloom | Half-res blur | 7-level | 7-level soft bloom | Temporal accumulated | 5-level, always on | Summed-area tables | Soft bloom + polynomial lens |
| UI | Into frame (praised) | Separate RT (criticised) | Into frame (praised) | Separate overlay (criticised) | Into frame + HUD mask | Scaleform vector/atlas | Pre-rendered widgets, compute composite |

---

## 5. Techniques worth copying, and weaknesses observed

### Worth copying (things he praises)
1. **PWYNO.** Remove passes from the graph when they have nothing to do: DOF, flares, SSR and histogram exposure in RE; DOF in Diablo IV gameplay; a 4×4 black reflection in Death Stranding cinematics ([Resident Evil][re], [Diablo IV][d4], [Death Stranding][ds]).
2. **Small, fully used G-buffers** in sensible formats (RE, Diablo IV) ([Resident Evil][re], [Diablo IV][d4]).
3. **A vertex-only, position-only prepass for static opaque geometry**, kept separate from skinned and alpha-tested geometry (Detroit) ([Detroit][dbh]).
4. **GPU-driven instance and cluster culling with a tiny occluder raster** feeding indirect draws (RE) ([Resident Evil][re]).
5. **Shadow maps in texture arrays** instead of giant atlases, and indirect shadow draws (RE) ([Resident Evil][re]).
6. **Packing near and far DOF into R11G11B10**, and sharing downscaled HDR between bloom and DOF (RE) ([Resident Evil][re]).
7. **Per-eye scissor rects** for small, expensive character passes (Death Stranding) ([Death Stranding][ds]).
8. **Instanced flares and lens dirt** (Death Stranding) ([Death Stranding][ds]).
9. **Detroit's quarter-res hair-accumulation split** of opaque and translucent hair, and its faithful separable SSS ([Detroit][dbh]).
10. **TAA hardening:** edge-history "contours" (Detroit) and responsive-AA effect masks (RE, PRAGMATA) ([Detroit][dbh], [PRAGMATA][prg]).
11. **1×1 placeholders** for absent inputs (Death Stranding) ([Death Stranding][ds]).
12. **One oversized full-screen triangle** (RE, God of War, Death Stranding) ([Resident Evil][re]).
13. **UI drawn into the frame**, grayscale BC4 UI art, and HUD-as-mask pixel skipping ([God of War][gow], [Diablo IV][d4]).
14. **Clear right before writing**, and only what you write (Diablo IV) ([Diablo IV][d4]).
15. **Scope discipline,** including camera-specific cheats such as negative lights for a fixed-camera portal (Diablo IV) ([Diablo IV][d4]).

### Trade-offs and weaknesses he observed
1. **Running invisible work:**
   - Elden Ring: DOF, light shafts and the per-frame LUT ([Elden Ring][er]).
   - Diablo IV: bloom, SSS and ground fog ([Diablo IV][d4]).
   - Detroit: rain, caustics, video, skinning copies and eye shadows ([Detroit][dbh]).
   - RE: the full graph under splash screens ([Resident Evil][re]).
   - PRAGMATA: the flare composite ([PRAGMATA][prg]).
2. **Poor culling:**
   - Detroit draws whole hidden interiors in every pass ([Detroit][dbh]).
   - Death Stranding overdraws foliage and shades hidden skin ([Death Stranding][ds]).
   - Elden Ring draws invisible decals ([Elden Ring][er]).
3. **Weak LODs** (Elden Ring) ([Elden Ring][er]).
4. **Dead or under-used targets and channels** (Elden Ring, God of War, Death Stranding, RE HBAO+) ([Elden Ring][er], [God of War][gow], [Death Stranding][ds], [Resident Evil][re]).
5. **Over-specialised vertex layouts** (RE, Death Stranding, Elden Ring).
6. **CPU-side frame architecture:** Elden Ring's descriptor churn and late GPU start, linked to its stutter ([Elden Ring][er]).
7. **Full-resolution AO** where half resolution would do (Diablo IV) ([Diablo IV][d4]).
8. **Half-res translucency** that degrades near-camera effects (Detroit) ([Detroit][dbh]).
9. **TAA blur and ghosting even in the best implementation** (Detroit) ([Detroit][dbh]).
10. **Forced, hidden sharpening** (RE CAS) ([Resident Evil][re]).
11. **Heavy lens effects** in PRAGMATA ([PRAGMATA][prg]).
12. **Runtime conversions that should be baked:**
    - Death Stranding re-encodes a cubemap every frame ([Death Stranding][ds]).
    - Elden Ring builds its 3D LUT every frame ([Elden Ring][er]).
13. **Settings and toggle bugs:**
    - Death Stranding's HDR toggle changes internal resolution ([Death Stranding][ds]).
    - Diablo IV needs the in-game HDR toggle even when Windows HDR is on ([Diablo IV][d4]).
    - PRAGMATA syncs graphics settings across devices through the cloud ([PRAGMATA][prg]).
    - Detroit hits recurring shader recompilation ([Detroit][dbh]).
14. **Unlabelled resources and obfuscation** that hinder debugging (Death Stranding, Diablo IV) ([Death Stranding][ds], [Diablo IV][d4]).

---

## 6. Agreement and disagreement with Threat Interactive

TI and Moniem do the same activity, a pass-by-pass GPU frame capture, but with different aims. TI measures **milliseconds per visual result** on a fixed mid-range target (3060, 1080p). Moniem documents **structure, formats and waste** on a high-end PC, usually at 4K, with no timings at all. Several of TI's numerical claims therefore have no counterpart here.

### Where they agree
- **TAA is a problem, not a solution.**
  - Moniem's Detroit aside reads like a milder TI thesis. He would rather play with aliasing than with blur and ghosting, says AA is the wrong use for temporal methods, and plugs r/FuckTAA ([Detroit][dbh]).
  - TI's position: AA must increase current-frame samples, and infinite-history TAA is a no-go ([RENDERING-PHILOSOPHY §13](../RENDERING-PHILOSOPHY.md#13-anti-aliasing-his-most-important-topic)).
  - Both rate Detroit's TAA above Unreal's.
- **Native over upscaling and frame generation.** Moniem turns them off and plays native ([PRAGMATA][prg], [Diablo IV][d4]). This matches TI's "upscaling isn't optimization".
- **Don't do invisible or wasted work.** PWYNO is the same instinct as TI's pointless-dispatch and buffer-copy counts (Jedi Survivor's ~400 dispatches; AW2's ~100 copies) and his "clear only what must be cleared".
- **Tight packing and channel economy.** Both reward compact G-buffers.
  - TI: Days Gone uses three 32-bit targets; 8-bit shadow masks; BC4 for single-channel opacity.
  - Moniem: RE's and Diablo IV's fully used G-buffers; BC4 for single-channel data in God of War ([God of War][gow]).
- **Vertex-only prepass.** TI insists a prepass must have no pixel-shader outputs. Moniem praises Detroit's position-only, VS-only static prepass ([Detroit][dbh]).
- **Half resolution for AO** when done properly (Moniem on Diablo IV's 4K SSAO ([Diablo IV][d4])). TI holds up NFS 2015's quarter-res interleaved HBAO.
- **Per-effect temporal is tolerable.** TI's rule is that an effect may keep *its own* small temporal accumulation but must not borrow frame-wide TAA. Many pipelines Moniem documents are built that way:
  - Diablo IV's separate AO, SSR and DOF temporal passes ([Diablo IV][d4]);
  - Detroit's SSR reprojection and HBAO's selective temporal filter ([Detroit][dbh]);
  - Death Stranding's temporal SSAO and bloom ([Death Stranding][ds]).
- **Heavy lens effects are a crutch.** Moniem's remark that PRAGMATA sometimes looked better before post ([PRAGMATA][prg]) echoes TI's "tryhard" criticism of constant chromatic aberration and distortion.
- **Baking.** Both like baked data for static content. Moniem criticises runtime conversions that should be baked; TI prefers baked probe GI for mostly static games.

### Where they differ (or Moniem's evidence complicates a TI claim)
- **Detroit facts.** TI cites Detroit as proof that forward rendering with MSAA works, that hair can be rendered well without TAA, and that its SSR is the gold standard with no ghosting and no TAA ([RENDERING-PHILOSOPHY §6, §11, §15](../RENDERING-PHILOSOPHY.md)). Moniem's PC captures show something different:
  - no MSAA at all; FXAA exists only as leftover code;
  - frame-wide compute TAA with contour history;
  - quarter-res hair accumulation that reads the previous frame;
  - SSR with temporal reprojection and a TAA-style filter;
  - blue noise throughout shadows, SSS, AO and volumetrics ([Detroit][dbh]).

  *(Inference: TI may be describing the PS4 version, or using "no TAA" to mean "doesn't rely on frame-wide TAA". Detroit's SSR temporal filter is self-contained, which TI's rules allow. On the PC version Moniem captured, the "forward + MSAA" claim does not hold.)*
- **Clears by full-screen triangle.** TI says never clear with a full-screen quad or triangle, because a hardware clear is always faster. Moniem *praises* Detroit's bind-once, draw-a-black-triangle clearing ([Detroit][dbh]). He objects to clears mainly for being excessive or inconsistently coloured, not for how they are issued.
- **Clustered and tiled lighting.** TI argues stencil-volume lighting is the most efficient and that clustered compute lighting measured slower per lit pixel. Moniem calls clustered forward the right scalable choice ([Detroit][dbh]) and endorses RE's clustered deferred for its level design ([Resident Evil][re]). The only stencil-volume-like light rendering in these posts is Diablo IV's "GBuffer lights", which he does not compare against clustered approaches ([Diablo IV][d4]).
- **Compute as a virtue.** Moniem treats heavy compute use as a sign of quality in itself. TI is warier: GPU-driven designs can hide CPU bloat, and debugger timings are distorted by async compute. Moniem never measures whether the compute passes are cheap.
- **GPU-driven culling and visibility buffers.** Moniem praises RE's GPU cluster culling, ExecuteIndirect and PRAGMATA's meshlet and visibility-buffer path ([Resident Evil][re], [PRAGMATA][prg]). TI accepts a visibility buffer only for thin, quad-hostile geometry and is sceptical of Nanite-style designs. They do agree that *good occlusion culling* matters: both criticise games that draw hidden interiors and foliage.
- **Dithering.** TI bans dithered hair and dithered transparency that rely on TAA. Moniem documents RE's blue-noise-dithered hair and translucency resolved by TAA, and Elden Ring's dither fades, without objecting ([Resident Evil][re], [Elden Ring][er]). He shows the pre-AA dither pattern but presents it as a technique, not a failure.
- **Blue noise.** TI wants blue noise only for self-denoised effects, and Bayer patterns for spatial denoising. Moniem simply reports blue noise as ubiquitous (Detroit, PRAGMATA) and does not grade the choice ([Detroit][dbh], [PRAGMATA][prg]).
- **Ray tracing.** TI calls hardware RT a "scam" and wants vendor-agnostic compute RT. Moniem treats PRAGMATA's hardware RT and denoiser as a natural progression from RE's SSR, and complains only about how well the BVH is managed ([PRAGMATA][prg]).
- **Shadows.**
  - TI forbids VSMs and noisy soft shadows. Moniem reports Diablo IV's VSM point-light cubes neutrally ([Diablo IV][d4]).
  - TI's top shadow tip, excluding floors and terrain from casters, is never examined in Moniem's posts.
  - Moniem likes shadow texture arrays for organisation; TI frames shadow layout purely in texel density and cost.
- **Tonemapping.** TI rejects Reinhard outright. Moniem says Reinhard is fine for Elden Ring's mood ([Elden Ring][er]).
- **BRDF.** TI treats the Lambert diffuse model as the root of the "Unreal look". Moniem never discusses diffuse BRDFs.
- **UI.** Moniem wants the UI drawn into the final frame to save a target ([Elden Ring][er]). TI wants the UI in its own target, gamma-corrected while overlaid, and never touched by TAA. *(Inference: these goals partly conflict. Drawing straight into the frame is fine for TI only if it happens after TAA, which is what God of War and RE do.)*
- **Method.** Moniem reports no milliseconds, captures at 4K on an RTX 3080 or 5070 Ti, and leaves several sections unfinished. TI builds every argument on 1080p millisecond budgets on a 3060. Moniem's verdicts are therefore about structural cleanliness, and you can't tell from his posts whether a criticised pass costs 5 µs or 5 ms.
- **Tone.** TI is polemical, especially about Unreal and Epic. Moniem is affectionate toward the studios he dissects ("To Capcom, with love"), frames his posts as exploration rather than judgement, and directs his sharpest criticism at Elden Ring's frame architecture and at uncredited reuse. He does share TI's distaste for Unreal: he lists it as an engine that will never interest him ([Death Stranding][ds]).

### Bottom line
On **values** they mostly agree:
- don't render what nobody sees;
- pack data tightly;
- keep the prepass lean;
- TAA is a reluctant compromise at best;
- native resolution beats upscaling.

On **techniques** they disagree:
- **Moniem** is comfortable with clustered lighting, GPU-driven culling, visibility buffers, hardware RT, blue-noise dithering and per-effect temporal accumulation, and judges them on structure rather than cost.
- **Threat Interactive** rejects most of these on measured cost and image-stability grounds.

Moniem's captures of Detroit are the most direct factual friction between the two sources.
