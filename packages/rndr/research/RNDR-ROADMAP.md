# rndr roadmap: what to change, according to everyone

This turns the library into a list of changes for `som/packages/rndr`, the real-time pipeline tria uses as "Realistic". [TRIA-COMPARISON.md](TRIA-COMPARISON.md) checked rndr against Threat Interactive alone. This document weighs each change against **every** source in the library and says where they agree and where they don't.

| Short name | Source |
|---|---|
| **TI** | [Threat Interactive](RENDERING-PHILOSOPHY.md) |
| **Acerola** | [Acerola](acerola/PHILOSOPHY.md) |
| **SimonDev** | [SimonDev](simondev/PHILOSOPHY.md) |
| **Courrèges** | [Adrian Courrèges' graphics studies](sources/adrian-courreges.md) |
| **BtPF** | [Behind the Pretty Frames](sources/behind-the-pretty-frames.md) |
| **Sanglard** | [Fabien Sanglard](sources/fabien-sanglard.md) |
| **Adv 06–15** | [SIGGRAPH Advances 2006–2015](sources/siggraph-advances-2006-2015.md) |
| **Adv 16–26** | [SIGGRAPH Advances 2016–2026](sources/siggraph-advances-2016-2025.md) |

File references point into `som/packages/rndr` (or `wgpu/`, `std/`) as of the comparison.

**How to read each item:**
- **Consensus** means every source that speaks to it agrees.
- **Contested** means credible sources disagree. The item then makes a recommendation and says what it costs you.
- **Effort:** S is about a day, M a few days, L a week or more.
- Each item says what to time before and after. What has been measured is in the next section.

## Measured on tria (2026-12-19)

`example/level`, an Apple M1 on the Low preset (it picks Low for M1/M2), render scale ¾ of a 2560×1440 window, so 1920×1080. The numbers come from `SOM_TIMES=1 SOM_SHOT=… SOM_FRAMES=300 SOM_TORCH=0`: each pass's GPU time averaged over 100 frames. A shot run draws while the window is hidden (`gpu.draw_hidden`). Run to run, a pass varies by about ±0.7 ms.

| pass | before | after | what changed |
|---|---|---|---|
| G-buffer | 13.4 | ~6.7 | parallax steps capped by the pixels the ray crosses, 2 refinements; relief neighbours only for height maps; the weathering's noise baked into a lattice texture (one sample, not eight hashes); a tiled look's edge direction from derivatives, not two more pieces |
| prepass | 0.46 | 0.21 | backs culled; positions alone, one draw |
| direct lighting | 13.9 | ~3.5 | its own kernel per shadow mode; the sun's soft shadow taken from its pass (below), not looked up per pixel |
| sun soft shadow | (in direct) | ~4.5 | Low has `denoise`; averaged over frames at half size before the upsample |
| SSAO | 10.5 | ~4.6 | average and blur at half size, a 4-tap surface-aware upsample; its points at half size; the upsample reads only the blurred half, which keeps each pixel's depth and facing; where each half-size pixel was found once a frame for it and the sun's soft shadow (`gbuffer::HalfBack`) |
| display | 8.7 | ~2 | film curve and grade looked up in a 32³ table (`post::Look`), made each frame, once per picture pixel in a kernel, then upscaled with grain |
| FXAA | 4.7 | 1.0 | edges judged by exposed, squeezed luma, not the GT7 film curve at 6 taps |
| sky specular, low | ~2.3 | 1.0 | its own kernel without the probes and the BVH walk |
| sky diffuse | ~2 | 1.0 | the material read once |
| particles | ~1.3 | 0.2–0.6 | added straight onto the picture, no target laid over it |
| **whole frame** | **~53** | **~30** | |

What measuring showed that the sections below expected otherwise:
- **§1.1 shadow caching:** the sun cascades take 0.4–0.7 ms. Caching them is worth little here.
- **§1.5 back-face culling:** done (`Material::cull_back`, `scene::Skin::two_sided` from glTF `doubleSided`, every OBJ material two-sided). It saves about 0.1 ms here (prepass 0.46 → 0.36, G-buffer unchanged): the M1's hidden-surface removal already drops what back faces would cost.
- **§1.6 light culling:** done: 16×16 tiles, bounds from each 4×4's depths, a word of light bits per 32 lights; lamps without a range get one from their brightness. The level has one light, the sun, which every tile has, so nothing is binned there. With 32 lamps added, deferred light went from 17.2 to 13.2 ms. The 8 ms "light loop" was the G-buffer decode (~4 ms, bandwidth) and the BRDF.
- **§2.4 position-only prepass:** done (`scene::Model::prepassed`, one draw): 0.36 → 0.21 ms.
- **§3.6 live-only particles:** already done (`draw_counted`).
- **Upsamples:** a full-size upsample costs about 1 ms of reading the G-buffer (a bare copy 0.36 ms; the pixel's own G-buffer reads 0.8–1.0 ms). Doing the sun's soft shadow's upsample in the passes that read it (lighting, subsurface), which have the surface already, measured the same whole frame (28.4 ms median over four interleaved rounds of 600 frames): the soft shadow lost 2 ms and the lighting gained 2 ms, even reading a single texel. Decided against (2026-12-19); merging the two upsamples into one kernel would tie SSAO to the soft shadow.
- **Per-pass times** overlap where one pass doesn't wait for the one before: taking a kernel from one pass to another moves time to the next pass's span. Only the whole frame, interleaved with a baseline (the level's ignored `.glb` characters copied into the worktree, or the camera differs), says what a change saves; it varies by ±1–3 ms from run to run on the M1.
- **Not in the docs:** GT7 costs about 25–30 `pow`/`exp` per pixel. A 3D LUT of film curve and grade (32³, remade when they change) would take most of the remaining display time. Of the procedural materials, the weathering now reads its noise from a baked lattice (`noise::baked`); baking whole surfaces would need unique texture space for the walls. With the weathering and the patterns at about 1.4 ms of a 6.7 ms G-buffer, a whole bake (hundreds of MB at the 1 cm the seams want) would save about 1 ms: decided against (2026-12-19). Parallax (~3 ms) is what's left of the G-buffer's extra cost.

---

## 0. Before anything: a budget and a baseline

Every source starts here, from different directions:
- **SimonDev:** "what's your budget?", then profile, fix the biggest thing, profile again.
- **Sanglard:** every engine he studied had a hard frame target on named hardware, and profiling kept overturning intuition. For example, Doom 3's front end was 91% vertex upload.
- **Acerola:** about 2 ms per big screen-space effect, benchmarked on a GTX 1660.
- **TI:** a millisecond budget per pass.
- **Adv 16–26:** DOOM 2016 published its whole console frame as a table (shadows ~3.0, prepass ~0.5, opaque ~6.5, deferred SS ~2.0, transparency ~1.5, post ~2.5 ms).

**Do:**
1. **Pick the target:** for example 1080p60 on the "Medium" GPU class from `settings.som:302-313`, plus one floor machine (M1/M2 → Low).
2. **Time `Display` and the UI.** They report 0 today (`pipeline.som:81`), so the frame total is incomplete.
3. **Make two or three fixed benchmark scenes,** each with a camera path: open exterior, lamp-lit interior, particles-heavy. Then record the per-pass F1 numbers as a baseline table (DOOM-style) in the repo.
4. **Add a worst-case number** (max frame over the path), not just the average. SimonDev's "don't let the worst case differ much from the average", and his Prototype particle budget.

Everything below should be judged against that table.

---

## 1. Consensus fixes: cheap, and every source agrees

### 1.1 Stop redrawing all shadow maps every frame — Consensus · M
**Today:**
- Cascades, local maps and the single map are cached only when `frame.characters.len == 0` (`cascades.som:300`, `sun.som:110-114`, `local.som:241-253`).
- Tria always has the player, so the whole merged level mesh is drawn into 4 cascades and every lamp's maps each frame.

**Sources:**
- **TI:** static caching is his "favourite optimization" (Black Ops III).
- **Courrèges:** DOOM caches its shadow atlas and composites only dynamic casters on top.
- **Adv 06–15:**
  - Insomniac (2012) caches cascades, scrolls them with the camera, and redraws only dynamic geometry.
  - Ryse (2014) uses a static 8k map and a **dedicated, tightly fitted character shadow map**, max-blended into the shadow mask.
- **Adv 16–26:** DOOM 2016's cached 8k×4k atlas costs about 3.0 ms in its frame table *with* caching.
- **Sanglard:** Quake's surface cache: reuse exact results until the input changes.

**Change:**
- Split casters into static (the level) and dynamic (characters, moving props).
- Keep a cached static depth layer per cascade/light and invalidate it only on fingerprint, view-snap or size change (`seen`/`drawn` already exist).
- Per frame, either:
  - **(a)** copy the static layer to the live layer and draw dynamic casters on top (Insomniac/DOOM); or
  - **(b)** draw characters into one small, tightly fitted character map and take `min` at lookup (Ryse). **(b)** avoids any copy and suits tria, which has one player.

**Measure:** the shadow stage's ms in the exterior and interior scenes, before and after.

### 1.2 Shadow-caster hygiene — Consensus · S–M
**Today:**
- `model.depth` contains every non-glass triangle (`scene.som:747-763`).
- Alpha-masked parts (foliage, fences) cast as solid slabs.
- Floors cast.
- No per-cascade culling.
- `cull_mode None` everywhere.

**Sources:**
- **TI:** exclude floors, and expose cull mode per asset.
- **Courrèges:** Deus Ex lets only large objects cast.
- **Acerola:** foliage "never" casts in games.
- **Adv 06–15:** Killzone Shadow Fall's shadow proxies cut shadow triangles by 60–80%.

**Change:**
1. Add per-material `casts_shadow` (default on; off for ground planes and tiny clutter).
2. Leave masked parts out of `model.depth`, or give them a masked depth draw.
3. Split `model.depth` into spatial chunks and frustum-cull per cascade (this falls out of §2.3).
4. Shadow pipelines with front-face or back-face culling chosen per material.

### 1.3 No per-frame noise without something to resolve it — Consensus on the rule; noise choice contested (see §4.2) · S
**Today:** these effects re-randomize every frame using `noise::per_frame`/`pair`, while default AA is FXAA, the soft-shadow denoiser is off in every preset, and SSR has no history:
- the PCSS search/filter rotation (`direct.som:440`), against its own comment at `cascades.som:174-176`;
- the SSR march start;
- the froxel lamp-halo sample.

Result: shimmer.

**Sources:**
- **TI:** each effect must be stable without frame TAA.
- **Adv 16–26:** idTech8 and Ghost of Tsushima give each stochastic system *its own* temporal filter. ORCA keeps no history at all. Every stochastic talk names ghosting or shimmer as the cost of relying on frame TAA.
- **Acerola:** temporal accumulation is fine, but he still disqualifies effects that flicker. Kuwahara's flicker was fixed at the source.

Nobody defends unresolved per-frame noise.

**Change:** a pipeline rule: **an effect may vary its noise per frame only if it has an accumulator.** Otherwise use a per-pixel pattern that's fixed over time.
- **PCSS:** a fixed per-pixel rotation. `noise::cell` already exists; add a small spatial blur if needed.
- **SSR:** a fixed start offset, or route it through `indirect::accumulated` like RT reflections (8 frames).
- **Lamp halos:** accumulate them in the froxel EMA, or fix the pattern.

### 1.4 Specular aliasing at the source — Consensus · S
**Today:**
- Mips are box-filtered, including normal maps, with no renormalization or roughness adjustment (`image/blocks.som:43-83`, `wgpu/texture.som:51-92`).
- There is no geometric specular AA.

**Sources:**
- **TI:** shimmer belongs here, not in TAA.
- **Adv 06–15:** Black Ops (2011) baked normal variance into gloss.
- **Adv 16–26:**
  - DOOM 2016 bakes Toksvig into smoothness.
  - CoD WWII (2018) prefilters normals and gloss.
  - Naughty Dog adopted TAA *because* FXAA couldn't fix shader aliasing. Fixing it at the source is what makes a non-TAA default viable.
- **SimonDev:** grass specular normals fade toward the terrain normal to avoid aliasing.

**Change:**
1. **Mip generation:** renormalize normals per mip and fold the lost length into roughness (Toksvig). Write the adjusted roughness into the `metal_rough` mips.
2. **Shader:** add Kaplanyan-style geometric specular AA in the G-buffer write. Widen roughness from the screen-space derivative of the normal; the gradients are already there (`gbuffer.som:645-797`).

### 1.5 Back-face culling — Consensus · S
**Today:** `cull_mode None` for every pipeline (`wgpu/shader.som:142-147`).

**Measured (2026-12-19, M1):** about 0.1 ms; see "Measured on tria". Worth it on a GPU without hidden-surface removal, once materials carry a double-sided flag.

**Change:** cull back faces by default. Keep `None` only for materials flagged double-sided (glTF `doubleSided`).
- Every source that touches culling treats this as the zeroth step. SimonDev's culling history starts below even frustum culling.

### 1.6 Light culling — Consensus that it's needed; method contested (§4.4) · M
**Today:**
- Every pixel loops over every light, up to 128 (`direct.som:177`; "no culling yet", `realtime.som:75`).
- `range == 0` means infinite.

**Sources:**
- Every source with a lighting section culls lights somehow:
  - **TI:** stencil volumes.
  - **Adv 06–15:** Killzone 2 stencil volumes; Avalanche clustered 64×64×16; Insomniac per-pixel linked lists.
  - **Adv 16–26:**
    - DOOM clustered forward; CoD Z-binning, which took the opaque pass from 9.0 to 7.65 ms;
    - Drobot's rasterized light proxies against Hi-Z, which took a whole frame from 17.5 to 14.4 ms;
    - Callisto's convex-hull clipping saved about 2 ms;
    - Uncharted 4's tile classification saved 30%.
  - **SimonDev's** light prepass used per-light screen quads.
- Nobody ships "all lights everywhere".

**Change, in order:**
1. **Give lamps a finite default `range`**, derived from intensity and a cutoff, so the existing early-out works.
2. **Tile binning** in compute: 16×16 tiles with depth min/max from the G-buffer, plus a per-tile light list read by `lit_by_lights`. This fits rndr's compute-first deferred design.
3. **Optionally, 1D Z-bins** (CoD) for tiles that span large depth ranges.

**Measure:** the "lighting" slot in the lamp-lit interior.

---

## 2. Structural changes: bandwidth and geometry

### 2.1 Shrink the G-buffer — Consensus · L
**Today:** 7 render targets packed to about **72 B/px**, and two copies (`surfaces` + `previous`) (`gbuffer.som:43-60`). That includes:
- RGBA32F world position (16 B);
- RGBA32F motion that is non-zero only for skinned characters (16 B);
- `triangle` (4 B).

**Sources:**

| Source | G-buffer it reports or recommends |
|---|---|
| **Courrèges** | MGS V: three 8-bit targets plus depth. DOOM and MGS V write velocity only for dynamic meshes and reconstruct the rest from depth. |
| **Adv 06–15** | CryEngine 3: 64 bits. Destiny: 96 bits with a material-ID → BRDF lookup. |
| **Adv 16–26** | Uncharted 4: compact 16-bit targets, plus one optional target only for fabric, hair and skin. Substrate: 12–72 B/px, *adaptive*, where 72 is the worst case. |
| **BtPF** | "Small, fully used G-buffers"; dead channels are a weakness. |
| **Acerola** | A precomputed 8-bit key instead of the 64-bit colour: −87.5% bandwidth, +50% speed. |
| **SimonDev** | His one-day engine also stored world position, and he lists that as a shortcut. |

**Change, in order:**
1. **Reconstruct position from depth plus the inverse view-projection.** Drop `position` (−16 B).
2. **Motion as RG16F screen-space velocity, written only by dynamic draws.** Static pixels reproject from depth and the previous camera, which `reproject.som` effectively does already (−12 B or more).
3. **Move `triangle` to a debug/tracer-only target** if the realtime path doesn't read it every frame.
4. **Make the optional lobes conditional, as Uncharted 4 and Substrate do.** `second`/`third` (coat, sheen, film, anisotropy, transmission) go into a target that only materials using them write, flagged by a bit in `first`.

This reaches about 32 B/px for common materials. Every screen-space kernel (lighting, AO, GI, SSR, SSS, TAA) reads less.

### 2.2 Intermediate image formats — Consensus · M
**Today:**
- Every `Image<Vec4>` is RGBA32F in a storage buffer: `direct`, `picture`, `finished`, the histories, `sun_seen` (one channel used) and the soft-shadow chain.
- Bilinear sampling is done by hand with 4 loads (`post/passes.som:177-191`).

**Sources:**
- **TI:** use RGBA16F for lighting and 8-bit shadow masks.
- **Courrèges:** Deus Ex's 8-bit, four-light shadow mask; MGS V packs linear depth next to AO.
- **BtPF:** RE packs DOF into R11G11B10.
- **Acerola:** sampler bilinear is free arithmetic; "you really can't get better than a single sample".

**Change:**
- Add typed images (`f16x4`, `r11g11b10`, `u8`) to `wgpu`.
- Add a texture-backed image type, so post, bloom, DOF and upscaling get hardware filtering.
- Move lighting and history to 16F and masks to 8-bit.

### 2.3 Visibility: chunked meshes, frustum culling, then Hi-Z — Consensus · M, then L
**Today:**
- The level is merged into **one mesh per material** (`scene.som:213, 616-640`).
- Nothing is culled: no frustum, occlusion or LOD culling.

**Sources:**
- **SimonDev:** the progression frustum → spatial → artist occluders → Hi-Z → two-pass GPU culling. He calls Cities: Skylines 2's frustum-only approach "a really big mistake". His Prototype story says a SIMD'd array plus a few hand-placed occluder boxes beat a clever tree.
- **Adv 16–26:**
  - DOOM Eternal culls about 70% of triangles on the GPU.
  - Nanite's two-pass HZB.
- **BtPF:** poor culling is the most common weakness he finds: Detroit draws hidden interiors in every pass.
- **Sanglard:** Doom 3's portals cost about 3% of front-end time. Trespasser shows what happens without any visibility structure.

**Change:**
1. **At build time, split each material mesh into spatial chunks** (for example a grid or BVH leaves of about 4–16k triangles), each with an AABB. Do the same for `model.depth`.
2. **Frustum-cull the chunks on the CPU** for the prepass, the G-buffer and each shadow cascade/light. Use indirect or multi-draw if `wgpu` allows; otherwise one draw per visible chunk.
3. **Later, two-pass Hi-Z occlusion in compute,** if the interior scenes show hidden-room overdraw (check with `SHOW_OVERDRAW`).

Don't build Nanite: see §5.

### 2.4 Depth: reversed-Z and a position-only prepass — Consensus · S
**Today:**
- Standard Z with Depth32F, near = 1, far = 20000 (`std/gpu/camera.som:24-25, 71-82`).
- The prepass reads the full `scene::Corner` vertex layout.

**Sources:**
- **Courrèges:** GTA V and MGS V use reversed float depth.
- **SimonDev:** standard 1/z depth puts about 90% of its precision in the first 10 m; reversed float is "a common trick".
- **BtPF:** Detroit's prepass is vertex-only and **position-only**, kept separate from skinned and masked geometry.
- **TI:** a vertex-only prepass.

**Change:**
- **Reversed-Z:** clear depth to 0, use a `Greater` compare, and swap near/far in `Camera::clip`. Every pass that reads depth needs adjusting.
- **Prepass:** feed it a position-only stream (the `Silhouette` layout shadows already use) with bit-identical transforms, so `Equal` still matches.

**Keep the prepass itself** (§4.6).

---

## 3. Per-effect improvements

### 3.1 Accumulator hygiene — Consensus · S
**Today:**
- `indirect::accumulated` keeps a running mean of up to 24 frames, rejected only on geometry, with no colour clamp (`occlusion.som:132-163`).
- When the torch toggles, AO, GI and reflections lag by up to 24 frames.

**Sources:**
- **Adv 16–26:**
  - Lumen rejects on depth and normal only, and its authors say exactly this makes it "slow to react", i.e. it ghosts.
  - CoD MW4's variable-rate RT spends extra rays where history is invalid.
  - Uncharted 4 and BtPF's RE/PRAGMATA use responsive masks.
- **TI:** short histories plus rejection.

**Change:**
1. Clamp history to the current frame's local min/max, as the TAA already does.
2. Reset `count` on light-change events (lamp toggles, sun moves). The sun already does this.
3. Cap AO/GI history at about 8–12 frames.
4. Optionally, when history is invalid, take more samples that frame (VRRT).

### 3.2 Ambient occlusion: half resolution, standing alone — Mostly consensus · S
**Today:** GTAO Medium is full resolution, depth-only, 2 slices × 6 steps, with IGN+R2 noise and a 24-frame history.

**Sources:**
- **Courrèges:** half-res AO with a depth-aware separable blur "that stands on its own without TAA" (UE4, GTA V).
- **BtPF:** full-resolution AO is a weakness (Diablo IV).
- **Adv 16–26:** GTAO in the PBS course ran at about 0.5 ms on PS4, half resolution, with temporal + spatial filtering.
- **TI:** GTAO is overrated (halos), and he prefers HBAO.
- **Acerola:** XeGTAO is the best public option, but expensive.

**Change:**
1. Run GTAO at half resolution with a bilateral upsample. Pack linear depth next to AO (MGS V).
2. Add a thickness heuristic against halos.

It's already right that AO isn't applied to direct light; keep that.

### 3.3 Reflections — Contested (SSR) · M
**Today:**
- **Medium:** mirror-ray SSR with a 5-tap blur, no history, reading the previous frame.
- **High:** RT reflections.
- **Fallback:** sky cube plus probes. There are no local cubemaps.

**Sources:**
- **Acerola:** SSR is "a complete and total sham".
- **TI:** stochastic SSR (Frostbite) is good, bad cubemaps are worse than none.
- **Adv 06–15:** Frostbite's stochastic SSR was *designed* around frame TAA resolving it.
- **Courrèges:** DOOM uses SSR with a probe fallback.
- **Adv 16–26:**
  - Pixel-projected reflections cost 0.95 ms against 20.6 ms brute-force SSR, flat reflectors only.
  - idTech8 cut RT specular on consoles in favour of SSR plus probes.

**Recommendation:**
- Keep RT reflections on High.
- For Medium:
  - give SSR an accumulator (§1.3) and GGX-sampled directions, so it's stochastic, with its own history rather than leaning on frame TAA;
  - fade it into the existing probe/sky fallback.
- If tria has large flat water or floors, PPR is the cheap special case.

### 3.4 GI: bake what doesn't change — Contested (baked vs runtime) · M
**Today:**
- Runtime DDGI-style probes: up to 8192 probes, 64 rays each, a quarter updated per frame.
- **Plus up to 8 visibility rays per pixel per frame**, with no history (`probes.som:181-209, 352`).

**Sources:**

*For precompute:*
- **TI:** static game → bake; Days Gone relights probes from the shadow map.
- **Adv 16–26:**
  - Shipped 60 fps games kept precomputed probes: CoD ~100k probes at 0.2–0.4 ms; Ghost of Tsushima sky-visibility probes at ~60 µs.
  - Treyarch's ambient cubes stop leaks with artist clip boxes.
- **Courrèges:** MGS V bakes SH volumes, lit at half resolution with a bilateral upsample.
- **Sanglard:** Quake's lightmaps.

*For runtime RT:*
- **Adv 16–26:** idTech8 at ~1.4–2.1 ms, 60 Hz on consoles, with its own temporal filter. AC Shadows moved because a bake was projected at 624 days and 1.9 TB.

*Why this resolves cleanly:* the reasons studios moved to runtime GI are bake time and disk space at AAA scale. Tria's hand-built levels have neither problem.

**Change:**
1. **Bake per level** the probe **visibility** (depth moments) and the probe positions/offsets. Optionally bake an initial radiance.
2. **Keep runtime relighting** for when the sun moves or lamps toggle: amortized, as today.
3. **Drop the per-pixel visibility rays.** Use the baked moments plus a normal/view bias, and artist clip volumes for leaks (Treyarch).

**Measure:** the "diffuse" slot plus `ProbeUpdate`, before and after.

### 3.5 BRDF details — Consensus · S
**Today:** Burley diffuse for direct light, Lambert for indirect, and no specular occlusion on direct light.

**Sources:**
- **TI:** Burley or better.
- **Acerola:** teaches Disney/Burley.
- **Adv 16–26:** Substrate builds on Chan's retroreflective diffuse; Callisto extended Lambert with diffuse Fresnel and retroreflection. Everyone is moving past Lambert.
- **Adv 16–26:** Uncharted 4 used bent-cone specular occlusion.

**Change:**
1. Apply the same diffuse model to probe and sky irradiance. It depends only on n·v and roughness.
2. Optionally evaluate Chan's model.
3. Specular occlusion from AO, or from the probe visibility, on characters.

### 3.6 Particles and low-frequency effects — Consensus · S–M
**Today:**
- One instanced draw of all 65,536 slots every frame, additive, at full resolution.
- No responsive mask.

**Sources:**
- **Acerola:** CS2 smoke at quarter resolution with "surprisingly little difference"; keep instance data on the GPU.
- **TI:** half-res FX with min/max depth (Fox).
- **Courrèges:** DOOM lights particles in a fixed-size atlas, independent of resolution.
- **BtPF:** Detroit's half-resolution translucency degrades near-camera effects. That's the caveat.
- **SimonDev:** Prototype's shared particle budget, with density scaled under load.

**Change:**
1. **Draw only live particles:** an indirect draw from the pool's counter.
2. **An optional half-resolution additive target** with a depth-aware upsample, for smoke and glows. Keep near-camera sparks at full resolution.
3. **A global particle budget** for the worst case.
4. **Write a responsive/reactive mask** for TAA mode.

### 3.7 Volumetrics — Consensus · S
- **Froxels:** fine as they are.
- **Lamp halos and any ray-marched fog extras:** quarter or half resolution, plus accumulation (Acerola's CS2; SimonDev's clouds, "it's a cloud").

---

## 4. Contested decisions you need to make

These are where the sources genuinely disagree. Each has a recommendation, but they're design calls for tria.

### 4.1 What is the default anti-aliasing?

| Source | Position |
|---|---|
| **TI** | MSAA + SMAA + a two-frame temporal pass; never long-history TAA. |
| **Acerola** | TAA is the normal denoiser; he mocks players who turn it off. |
| **Adv 16–26** | Decima shipped FXAA + a **two-frame** resolve (raw previous frame, no accumulated history) at ≤1 ms on PS4, after finding SMAA ~2 ms on grass. Filmic SMAA T2x at ~1 ms (CoD). Uncharted 4's long TAA needed a sharpen pass and stencil-based ghost rejection. |
| **Adv 06–15** | Crytek replaced SMAA's 2-frame mode with an accumulation buffer; The Order's MSAA still came with long-history TAA. |
| **Courrèges** | FXAA-only deferred (MGS V) shows jaggies. |

**Recommendation:**
1. Make **SMAA 1x** the default spatial AA. It's three compute passes, and rndr's FXAA already finds edges on tonemapped luma.
2. Add **a two-frame temporal mode, Decima-style**. It reuses the previous frame's *raw* jittered input, not an accumulated history, so it can't ghost for more than one frame. rndr's world-position reprojection is an advantage here.
3. Keep the existing TAA as an option, and harden it: a responsive mask (§3.6) and object-boundary rejection (Uncharted 4).

This only works if §1.3 and §1.4 are done first, so that nothing depends on accumulation to look stable.

### 4.2 Which noise?
**Positions:**
- **TI:** IGN never. Use Bayer for spatially denoised effects and blue noise for temporally accumulated ones.
- **Acerola:** IGN is "the most underrated graphics invention of the past decade".
- **Adv 06–15:** IGN was designed for temporal stability.
- **Adv 16–26:** MegaLights uses spatio-temporal blue noise.

**What the sources actually disagree on** is IGN *with* a frame TAA, which is Acerola's case. Without frame TAA, which is rndr's default, IGN's advantage mostly disappears.

**Recommendation:**
- **Effects with an accumulator** (AO, GI, RT reflections, SSS): a 64×64×N spatio-temporal blue-noise texture. It converges faster at the same history length, and everyone except Acerola prefers it.
- **Effects without an accumulator:** a fixed per-pixel pattern (Bayer, or IGN with no frame offset) plus a small spatial blur.
- **Output dither:** keep IGN. Acerola's case for it is strongest there.

**Done (2026-12-19):** `noise::Blue` (`std/noise/blue.som`): four 64×64 void-and-cluster pictures made once on the CPU (a Gaussian of σ 1.5, about 0.3 s), a number moved on by the golden ratio (one) or R2 (two) each frame, and `noise::bayer` for the fixed patterns. The accumulated passes use it (`Frame::blue`): ray traced and GTAO/SSAO occlusion, ray traced bounce and reflection, SSR, the screen probes' turns, the sun's soft shadow filter, the subsurface gathers. What measuring showed (`std/noise/blue.som`'s tests; a point sampled a frame at each pixel of 64×64, the frames averaged and blurred 5×5, over four shapes): the squared error of 1, 2, 4 and 8 frames added is 0.8 or less of IGN's, with the largest gain in the first frames (what a pass with no history has) and where IGN's lattice happens to line up with the shape (IGN is at 0.11 RMSE on one shape after 3 frames where blue is at 0.03); over 16 frames IGN's lattice is ahead on smooth shapes. So: the same history length, a nearer picture while the history is short, no pattern.

### 4.3 Render scale and upscaling
**Positions:**
- **TI:** native resolution; cut effects instead.
- **Acerola:** native 4K is "largely a myth", and a good upscaler beats bilinear.
- **Adv 16–26:**
  - Epic's numbers all assume TSR from about 1080p.
  - FSR 1 is purely spatial, so it adds no temporal artifacts, but it needs anti-aliased input.
  - Tatarchuk notes most players are still on 1080p.

**Recommendation:**
- Keep **Low at 0.75** for now, but replace the plain bilinear stretch in `Display` with an FSR 1-style edge-adaptive upscale plus RCAS, after SMAA.
- Don't add a temporal upscaler as a default path.

### 4.4 How to cull lights
**Positions:**
- **TI:** stencil volumes beat clustered per lit pixel.
- **Adv 06–15 and 16–26:** clustered/tiled is the robust default (Avalanche, DOOM, CoD). Rasterized light proxies against Hi-Z (Drobot) are close to TI's stencil idea, and won 3 ms in occluded scenes.

**Recommendation:** tiles first (§1.6), because they fit rndr's compute pipeline. Try rasterized light volumes against the existing depth only if tile lists stay hot in the interior benchmark.

### 4.5 Bake or trace GI?
See §3.4. Tria's levels are small and hand-made, so the production argument for runtime GI doesn't apply. **Bake visibility; relight at runtime.**

### 4.6 Full or partial prepass?
**Positions:**
- **TI:** a partial prepass of only the big occluders, ≤0.3 ms.
- **Sanglard:** Doom 3's full prepass cost about 5% of back-end time.
- **Courrèges / Adv 16–26:** DOOM keeps a full prepass at about 0.5 ms.
- **Adv 16–26:** HDRP always prepasses forward opaques.

**Recommendation:** keep the full vertex-only prepass with the `Equal` test (it's already right) and make it position-only (§2.4). Only move to occluder selection if the prepass shows up in the profile.

### 4.7 Tonemapper
**Positions:**
- **TI:** GT7.
- **Acerola:** dropped ACES for a Hable curve; never mentions AgX or GT7.
- **Adv 16–26:** Callisto shipped the GT tonemapper for its linear midsection, and the GT7 tonemapping talk was in the 2025 PBS course.

**Recommendation:**
- Add `Tonemap::Gt` alongside AgX and compare them in the benchmark scenes.
- Separately, fix output to piecewise sRGB, not `pow(1/2.2)`.
- Use `*_SRGB` BC formats so filtering happens in linear space.

---

## 5. Things not to do

- **Don't build a Nanite-style visibility buffer.** Its own authors list foliage overdraw, no hardware Hi-Z, dependence on last frame's depth, and TAA-hidden LOD switches (Adv 16–26). The Tencent mobile port has a steep performance floor. Tria's content doesn't have the density problem Nanite solves, and chunked culling (§2.3) gets the easy wins.
- **Don't make frame TAA the denoiser of record.** That is the 2015 shift the course itself documents (Adv 06–15 §3.2) and every later stochastic talk names its ghosting cost. Even its proponents are moving back toward per-system filters (idTech8, VRRT, ORCA).
- **Don't add frame generation or ML reconstruction.** Acerola and TI agree completely here: DLSS 5 costs 26.8 ms on its own. PSSR's 2026 upgrade itself moved back to closed-form TAA steps.
- **Don't treat SSR as the only reflection layer** (§3.3).
- **Don't chase small costs before the budget table exists** (§0). SimonDev warns against "scraping the bottom of the barrel"; Acerola calls fixating on negligible costs "self-satisfaction".
- **Don't run passes that have nothing to do.** BtPF calls this "PWYNO". rndr's `Stage::when` already does it for glass, particles and SSS; extend it to bloom at intensity 0, and to the 4096² single sun map allocated even in cascaded mode (`realtime.som:365`, about 64 MiB).

---

## 6. Suggested order

| # | Item | Section | Effort | Expected win |
|---|---|---|---|---|
| 0 | Budget, baseline table, time Display/UI | §0 | S | Makes everything else measurable |
| 1 | Back-face culling | §1.5 | S | Raster stages: fewer triangles drawn |
| 2 | Shadow caching with a character map | §1.1 | M | Likely the biggest single ms win |
| 3 | Caster hygiene: masked parts, floors, cull modes | §1.2 | S–M | Shadow ms; fixes slab shadows |
| 4 | Fixed noise where there's no accumulator | §1.3 | S | Removes shimmer at default settings |
| 5 | Toksvig mips + geometric specular AA | §1.4 | S | Removes shimmer at the source |
| 6 | Finite lamp range + tiled light lists | §1.6 | M | Lighting ms in lamp-lit scenes |
| 7 | Accumulator clamp, reset, shorter history | §3.1 | S | Torch lag and ghosting |
| 8 | Reversed-Z + position-only prepass | §2.4 | S | Precision; prepass bandwidth |
| 9 | Chunked meshes + frustum culling (incl. shadows) | §2.3 | M | All raster stages |
| 10 | SMAA 1x default + two-frame temporal mode | §4.1 | M | AA quality without smear |
| 11 | Live-only particle draw, half-res option, budget | §3.6 | S–M | Particles ms, worst case |
| 12 | Half-res GTAO + thickness | §3.2 | S | AO ms |
| 13 | Baked probe visibility, drop per-pixel rays | §3.4 | M | Diffuse GI ms |
| 14 | G-buffer shrink | §2.1 | L | Every screen-space kernel |
| 15 | Typed/texture-backed intermediate images | §2.2 | M | Bandwidth; hardware filtering |
| 16 | GT tonemap, piecewise sRGB, sRGB BC | §4.7 | S | Colour correctness |
| 17 | Stochastic SSR with own history | §3.3 | M | Medium-preset reflections |
| 18 | Blue noise for accumulated effects | §4.2 | S | Faster convergence |
| 19 | FSR1-style upscale for Low | §4.3 | S | Low-preset sharpness |
| 20 | Hi-Z occlusion culling | §2.3 | L | Only if interiors show overdraw |

Items 1–7 are mostly self-contained and don't depend on each other. Item 14 touches every kernel, so it's best done in one sweep with item 15.
