# Tria's renderer vs. Threat Interactive's rendering philosophy

This compares `som/packages/rndr` (the `realtime` pipeline Tria uses as "Realistic") against the positions summarized in [RENDERING-PHILOSOPHY.md](RENDERING-PHILOSOPHY.md). Section links like §13 point to that document.

- **Basis:** the code as of `f06a41ef`. Four read-throughs of the renderer, with the headline claims spot-checked against the source.
- **What this is not:** no timings were measured. Where cost is discussed, it's from reading the code. Confirm with the F1 → Performance panel before acting.
- **Scope note:** the philosophy targets shipping a 1080p60 action game on PS5/3060-class hardware. Tria's renderer is also a research testbed: it has a path tracer (`reallife`) and many ray-traced alternatives. Some "divergences" below are deliberate choices, and they're marked as such.

**Legend:** ✅ matches his view · ⚠️ partially · ❌ goes against it · ➖ he has no strong view, or it doesn't apply

---

## Scorecard

| Phase | Tria today | Verdict |
|---|---|---|
| **Clears** | Hardware load-op clears only. Compute images are never cleared, just overwritten. | ✅ exactly his rule |
| **Depth prepass** | On by default. Vertex-only. Excludes alpha-masked meshes and glass. Base pass uses `Equal`. | ✅ mostly; ⚠️ no size-based selection, and it uses the full vertex layout |
| **Draw order / culling / LOD** | One draw per material. No frustum culling, no occlusion culling, no LODs. `cull_mode None` everywhere. | ❌ (fine at Tria's current scale) |
| **G-buffer** | 7 MRTs, **72 B/px**, RGBA32F world position + RGBA32F motion. Packed to storage buffers with a compute pass. | ❌ the opposite of "compact G-buffer" |
| **Intermediate images** | Every `Image<Vec4>` is RGBA32F (16 B/px), even single-channel ones (`sun_seen`). | ❌ bandwidth |
| **Direct lighting** | One full-screen compute pass; **every pixel loops over every light (≤128)**. No volumes, no stencil, no tiles. | ❌ his #1 lighting point |
| **BRDF** | Burley diffuse (direct only), GGX, multi-scatter, coat/sheen/anisotropy. Indirect is Lambert. | ✅ strongly; ⚠️ indirect is Lambert, no bent normals |
| **Sun shadows** | 4×2048² cascades, sphere-fit and texel-snapped, PCSS with contact hardening, receiver-plane bias. | ✅ technique; ❌ caching defeated, masked casters, floors drawn, per-frame IGN noise without history |
| **Local shadows** | 1024²×24 layers, greedy selection. Unselected lights get **no shadow**. Single bilinear compare. | ⚠️ |
| **GI** | Runtime DDGI-style probe grid (software or hardware rays, amortized 1/4 per frame), plus up to 8 visibility rays per pixel. Alternatives: screen probes, RT bounce. | ⚠️ his "relit probes" idea, but traced per frame rather than baked |
| **AO** | GTAO (default), SSAO, RTAO. Own temporal accumulation. Not applied to direct light. | ⚠️ he calls GTAO overrated, but "not on direct light" is ✅ |
| **Reflections** | RT reflections (High) / mirror-ray SSR + blur, no history (Medium) / sky cube + probe "room light". No local cubemaps. | ⚠️ SSR isn't stochastic; ✅ no bad local cubemaps |
| **Ray tracing** | Software-BVH fallback when there are no hardware ray queries. | ✅ "vendor-agnostic compute RT" is literally his ask |
| **Temporal stability** | Every noisy effect has **its own** accumulator (AO 24, GI 24, refl 8, SSS 12, froxels EMA). Frame TAA is off by default. | ✅ his central principle; ⚠️ no colour clamping on those histories, and long history lengths |
| **Anti-aliasing** | Default **FXAA** (console-style constants). Optional TAA (Halton-16, 3×3 AABB clamp, blend 0.1). No SMAA, no MSAA in the deferred path. | ⚠️ no morphological AA (SMAA), no geometric samples; TAA is long-history |
| **Specular aliasing** | Mips are a plain box filter; normals aren't renormalized; no Toksvig/geometric specular AA. | ❌ he treats this as the real fix for shimmer |
| **Textures** | BC1/BC3 colour+data, BC5 normals, opacity in a separate RGBA8. Filtered in gamma space (non-sRGB BC). | ⚠️ |
| **Noise** | IGN almost everywhere. No blue noise, no Bayer. | ❌ "IGN: never" |
| **Tonemap / output** | AgX default (ACES/Reinhard optional), pow-2.2 gamma, auto exposure from a geometric mean. | ❌ he rejects AgX/ACES/Reinhard and wants GT7 |
| **Bloom** | Dual Kawase (or Gaussian), half-res, 6 levels; off by default. | ✅ |
| **Motion blur / DOF / CA / grain** | None. | ✅ (no "tryhard" post) |
| **Particles** | One instanced draw of all 65,536 slots, additive, full-res, soft via G-buffer. | ⚠️ he wants half-res min/max depth for low-frequency FX |
| **Profiling** | Per-pass GPU timestamps in F1, memory by owner, `--profile` per kernel. | ✅ how he works |

---

## Phase by phase

### 1. Clears — ✅
- Attachments use `LoadOp::Clear` on the first draw of the frame, then `Load` (`wgpu/material.som:882-913`, `:528-539`).
- Compute images are fully rewritten by `fill` and never cleared.
- That is his "clear only what must be cleared, never with a full-screen quad" rule (§3).
- Nothing to change.

### 2. Depth prepass — ✅ / ⚠️
**What matches §4:**
- Vertex-only: there is no fragment stage (`wgpu/material.som:380-396`).
- No textures, velocity or normals.
- **Alpha-masked meshes are excluded** (`gbuffer/gbuffer.som:1102-1117`), and so are glass and characters.
- Non-masked base-pass draws use `DepthTest::Equal` with writes off (`gbuffer.som:1121-1135`).

**Gaps:**
- **No size/occluder selection.** Every opaque material mesh is prepassed. He'd keep only big, close occluders. This matters less here, because meshes are merged per material, so a "mesh" is often scattered across the whole level.
- **Full `scene::Corner` vertex layout** in the prepass instead of the position-only `Silhouette` stream shadows already use (`scene.som:229`). The prepass fetches bytes it never reads. Fix: give the prepass a position-only vertex buffer with identical transforms (it must match bit-exactly for `Equal`).
- **No draw ordering.** Draws are in `model.meshes` order. He'd draw the prepassed content last in the base pass; Tria's `Equal` test already makes that moot for opaque meshes.

### 3. Geometry, culling, LODs — ❌ (deliberate for now)
- **No frustum culling, no occlusion culling, no LODs, no LOD transitions** (grep finds none in `rndr`, `model` or `tria`).
- **`cull_mode None` for every pipeline**, including depth and shadows (`wgpu/shader.som:142-147`). Every back face is rasterized in the prepass, the G-buffer and 4 cascades.

His view (§5) is that quad overdraw and real LODs come first. For Tria's hand-built scenes this is probably not where the frame goes, but `cull_mode None` is an easy win:
- **Back-face cull** the prepass and G-buffer. Keep `None` only for materials flagged double-sided (glTF has the flag).
- For **shadows**, expose a per-material cull mode, as he recommends. Front-face culling for shadows also helps acne.

### 4. G-buffer — ❌ the biggest divergence
**Layout** (`gbuffer/gbuffer.som:43-60`):

| Field | Format | Size |
|---|---|---|
| `position` | RGBA32F | 16 B |
| `motion` | RGBA32F | 16 B |
| `part` | R32Uint | 4 B |
| `triangle` | R32Uint | 4 B |
| `first` | RGBA32Sint | 16 B |
| `second` | RGBA32Sint | 16 B |
| `third` | RG32Sint | 8 B |
| **Total, packed into a storage buffer** | | **≈72 B/px** |
| Depth (separate) | D32 | 4 B |

The packing itself is careful: 10:10:10 albedo, octahedral normals, 8-bit material params, shared-exponent glow. Every lighting, AO, GI, SSR and SSS kernel then reads from this.

Against §6 ("Days Gone fits in three 32-bit targets", "every bit read per light per pixel costs"):
- **World position is stored, not reconstructed.** 16 B/px could be 0 B: rebuild it from the depth you already have, plus the camera.
- **`motion` is RGBA32F but is non-zero only for skinned characters** (`gbuffer.som:589-591, 777`). An RG16F screen-space velocity, or a flag plus the skin's previous position, would do.
- **`triangle`** (4 B) is read by the tracer; consider whether the realtime path needs it every frame.
- **Two full copies** exist (`surfaces` + `previous`) for reprojection. That doubles the cost of everything above.

Getting to around 32 B/px wouldn't change any image, but it would cut bandwidth for **every** screen-space kernel, which he says is where most pixel shaders are bound (§2).

### 5. Intermediate images — ❌
- `gpu::Image<Vec4>` is **RGBA32F in a storage buffer** (`wgpu/buffer.som:112`, `targets.som:121`).
- That covers `output.direct`, `picture`, `finished`, the TAA history, `sun_seen` (only `.x` used), the soft-shadow chain and the SSS intermediates.
- He'd want RGBA16F for lighting (§7) and R8/R16 for masks (§6: "shadow masks should be 8-bit").
- A typed `Image<f16x4>` / `Image<u8>` would help here, as would a texture-backed image so bilinear filtering isn't done by hand with 4 loads (`post/passes.som:177-191`).

### 6. Direct lighting — ❌ his #1 lighting rule
- `DeferredDirect` is one compute fill where **every pixel loops over all lights** (`direct/direct.som:177`).
- The only early-out is past `range` or outside the cone (`:181`). `range == 0` means infinite reach (`scene/scene.som:372-380`).
- The code itself says so: *"every pixel is lit by each of them, with no culling yet. The Bistro has 71."* (`realtime/realtime.som:75`).

He would call this the worst case of §7: every pixel pays for every light. The full-screen version of his "stencil volume" approach doesn't map directly onto a compute-only pipeline, but the same idea does. Options:
1. **Tiled light lists (cheapest change).** A small compute pass bins lights per 16×16 tile using the tile's depth min/max. `lit_by_lights` then loops only the tile's list. He measured tiled/clustered as slower than stencil volumes *per light-pixel* (§7), but against "all lights everywhere" it is still a large win.
2. **Raster light volumes** into the existing depth: draw each light's sphere/cone with depth test, writing a per-pixel light mask or accumulating directly. This is closest to his preferred approach, and `wgpu` already has the raster path.
3. **At minimum,** give every lamp a finite `range` by default, so the existing early-out can do its job.

The **ForwardDirect** alternative is interesting under his view, because it has **4× MSAA** (`direct.som:351-415`): forward plus MSAA is Half-Life: Alyx (§13). As written, though, it:
- doesn't reuse the prepass depth;
- doesn't draw characters;
- has no light culling either.

### 7. BRDF — ✅
- **Burley diffuse is the default** (`pbr/pbr.som:394`, `settings.som:250`): exactly what he asks for over Lambert (§7).
- GGX with multi-scatter compensation (`pbr.som:465-468`), clear coat, sheen (Charlie), thin film and anisotropy are richer than most of the games he praises.

**Gaps:**
- **Indirect diffuse stays Lambert** (`settings.som:137`; `direct.som:115-117`). For consistency, apply the Burley retroreflection term to probe and sky irradiance too. It's cheap: it depends only on n·v and roughness.
- **No specular occlusion on direct light, no bent normals.** He calls bent normals the fix for "specular glow" on faces and eyes. The G-buffer occlusion byte isn't used by direct lighting; indirect specular does use Lagarde specular occlusion (`indirect/environment.som:8-11`).
- The uncorrelated Smith G1·G1 is fine. Height-correlated Smith is the modern default and costs the same.

### 8. Shadows
**Sun cascades — technique ✅.**
- Bounding-sphere fit, texel snapping, log split, cascade blending, normal offset and **receiver-plane depth bias**. This is the kind of competent CSM he says Unreal lacks (§8).
- PCSS search/filter tap counts scale with quality and are halved in far cascades (`shadows/cascades.som:145-207`).

**Problems:**
1. **Caching is defeated in Tria.** `unchanged` requires `frame.characters.len == 0` (`cascades.som:300`), and the local-shadow and single-map paths have the same rule. Tria always has the player, so **all 4 cascades and all local maps redraw the whole level every frame**.
   - His favourite fix (§8, Black Ops III): keep a cached static map, copy or restore it, then draw only the dynamic casters.
   - Or, as he suggests for Callisto: draw characters into a **separate small map** and combine at lookup.
   - Either way the static level gets drawn once.
2. **Alpha-masked geometry casts as solid.** `model.depth` is a position-only mesh of all non-glass triangles, with no mask check (`scene/scene.som:747-763`). Foliage and fences cast slab shadows. Either exclude masked parts or give them a masked shadow draw. (He'd also prefer impostors or distance fields for far foliage.)
3. **Floors aren't excluded.** He calls this his most repeated tip (§8). Add a per-material "casts shadow" flag; the ground plane rarely needs to cast.
4. **No per-cascade caster culling.** Each cascade draws the whole merged mesh (`cascades.som:311-317`).
5. **PCSS rotation noise changes every frame** (`noise::per_frame` = IGN + golden-ratio shift, `direct.som:440`), but **nothing accumulates it**, because default AA is FXAA and the soft-shadow denoiser is off in every preset. The result is shimmering penumbrae.
   - The code's own comment says the *search* rotation should stay fixed per pixel (`cascades.som:174-176`), while the deferred path rotates both.
   - Fix: when nothing will accumulate, use the static world-space `noise::cell` rotation (already used by forward/glass) or a fixed per-pixel blue-noise rotation.
   - That's exactly his "each effect must be stable without frame TAA" rule (§14).
6. **The single-map 4096² is allocated even in cascaded mode** (`realtime.som:365`): about 64 MiB unused.

**Local lights:**
- 24 layers; a point light uses 6, so **at most 4 shadowed point lights**.
- Lights outside the greedy selection get **no shadow and light through walls** (`local.som:207-235`). He'd say a lamp shadow that pops off is worse than a cheaper one: fade shadows with distance instead of dropping them, and scale per-light resolution with distance (Wicked Engine style, §8).
- Lookup is a single bilinear compare. Fine for small lamps.

**Not present:** screen-space contact shadows and distance-field far shadows. He recommends both, the first especially for characters (Bend's open-source implementation, §8).

### 9. Global illumination — ⚠️
**`ProbeLight` + `ProbeUpdate`** (`indirect/probes.som`) is a DDGI-style runtime probe grid:
- ≤8,192 probes, 64 rays each, a quarter of them refreshed per frame, octahedral irradiance plus depth moments, Chebyshev visibility.
- **Leak fix:** up to 8 visibility rays per pixel per frame (`probes.som:181-209, 352`). This is the expensive part, and it has no history.
- **Multi-bounce** comes from feeding the probes back into themselves.

Against §9:
- **Matches:** "Days Gone: probes relit by the sun shadow map, amortized over frames" and "DDGI is acceptable". The amortization (1/4 per frame, warm-up, sun-move retune) is exactly what he praises.
- **Differs:** Tria's levels are static. His "static game → precompute" argument would be to **bake the probe radiance transfer once per level** and only relight when the sun moves. The visibility (depth moments) can certainly be baked: it only changes with geometry.
- **The per-pixel visibility rays** are the part he'd question. Baked probe visibility plus a normal/view bias is the usual answer, at 0 rays per pixel. Screen pixels already blend "loose" weights.
- **Characters are not in the ray scene.** They neither occlude nor bounce (`realtime.som:100-101`). That's acceptable for him (§9 Days Gone has no indirect shadows), but a capsule/SDF occluder for the player would give the "grounding" he wants from AO.

### 10. Ambient occlusion — ⚠️
- **Default: GTAO** (Medium = depth-only 2 slices × 6 steps, full-res). It uses **geometric** normals, which is good for stability.
- It is **not applied to direct light**, only to indirect diffuse and specular (`composite/combine.som:30-42`). That's precisely his "AO should be light-aware" point (§10). ✅
- He calls GTAO overrated because of halos and "occlusion regardless of occluder size". Tria's only halo handling is a linear falloff from 1× to 2× reach (`indirect/occlusion.som:428-429`).
- **Suggestions:**
  - Add a thickness heuristic, so thin objects don't occlude to infinity.
  - Consider an HBAO-style small radius, with the probe depth atlas covering large-scale occlusion. Tria already has that: the probes' "openness" term.
- **Noise:** IGN + R2 with a 24-frame history and no colour clamp. Fine for AO (it changes slowly), but see the noise section below.

### 11. Reflections — ⚠️
- **SSR (Medium)** marches the **mirror** direction only and fakes roughness with a 5-tap blur, with **no history** (`indirect/screenspace.som`). It also reads the **previous** frame's finished image.
- He'd point to stochastic GGX-sampled SSR with a small denoise (Frostbite; Detroit as gold standard, §11).
- Meanwhile the march start is jittered per frame with IGN and nothing averages it (FXAA default), so expect crawling on glossy floors.
- Either keep the start offset fixed per pixel, or route SSR through the same `Accumulator` the RT reflections use (8 frames).
- **No local cubemaps:** ✅ he says bad cubemaps are worse than none. The fallback chain (sky cube with Lagarde specular occlusion, plus probe "room light") is close to his "SSR → simple traced proxies → sky" plan.

### 12. Ray tracing — ✅ by his own standard
- `ray::Traced` keeps both a software two-level BVH and a hardware TLAS. It falls back to walking the BVH in compute when ray queries are missing (`std/gpu/ray/packed.som`).
- That is **vendor-agnostic compute RT**, which is exactly what he argues for (§12).
- The presets are sensible about cost: ray-heavy settings only by default where hardware ray queries exist (`settings.som:302-313`).
- **His caveat applies:** RT should be the fallback after cheaper layers, not the first layer. On High, reflections go straight to rays.

### 13. Temporal handling — ✅ the strongest agreement
His central rule (§14) is that every effect owns its temporal stability and nothing leans on frame-wide TAA. Tria does that:
- AO, RT GI and screen probes accumulate 24 frames.
- RT reflections accumulate 8, SSS 12, the soft shadow 8.
- Froxels use an EMA of 0.1 still / 0.25 moving.
- Each has its own same-surface reprojection (`std/gpu/reproject.som`), and **frame TAA is off by default**.

**Where it falls short:**
- **No colour/neighbourhood clamping** in `indirect::accumulated` (`occlusion.som:132-163`). History is rejected only on geometry. A lamp switching off (Tria's torch) leaves AO/GI/reflection lag for up to 24 frames. He'd want short histories plus rejection:
  - clamp each history to the current frame's local min/max (as the TAA already does);
  - or reset `count` on a lighting-change event. The sun already does this; do it for lamps too.
- **Effects with per-frame noise and no history:** the PCSS rotation, the SSR start offset and the froxel lamp-halo shadow sample. These shimmer unless TAA is on (see §8.5, §11).

### 14. Anti-aliasing — ⚠️
**Default FXAA** (`post/settings.som:18-19`; `post/passes.som:162-249`):
- It uses the **console** constants (`FXAA_SPAN 8`, `REDUCE_*`).
- He'd say use FXAA 3.11 **PC** with **preset 39, subpix off** (§13).
- Better: **SMAA 1x**, which he calls "the only viable morphological option". It's three compute-friendly passes, and Tria's FXAA already detects edges on tonemapped luma.

**TAA:**
- Halton-16 jitter, reprojection from **world position plus motion** with geometric rejection. That's better than most velocity-buffer TAAs.
- 3×3 AABB clamp in a luma-squeezed space.
- **Blend 0.1**, i.e. about a 10-frame history.
- He'd shorten it toward a two-frame blend (§13), add a **responsive mask** for particles (they're additive and reproject using the surface behind them, `effects.som`), and jitter texture UVs with the camera instead of relying on accumulation for texture detail.

**MSAA:** unavailable in the deferred path. The G-buffer is single-sample and packed into buffers. It exists only in ForwardDirect and glass.
- Adding MSAA to a 72 B/px G-buffer would be expensive.
- Shrinking the G-buffer first (§4 above) makes **2× MSAA + SMAA** (his "SMAA 4x" recipe) plausible later.

**Specular aliasing: ❌ the real gap.**
- Mips are a **plain 2×2 box average** on the BC path, including normal maps, with **no renormalization and no roughness adjustment** (`image/blocks.som:43-83`). The uncompressed path averages squares for every texture, normals included (`wgpu/texture.som:51-92`).
- There's no Toksvig/LEAN and no geometric specular AA (grep finds none).
- That's the shimmer he says people wrongly hand to TAA (§13 step 4). Two fixes, both cheap:
  1. **Mip generation:** renormalize normals per mip, and fold the lost normal length into roughness (Toksvig) when building the `metal_rough` mips.
  2. **Shader:** Kaplanyan/Tokuyoshi geometric specular AA (screen-space normal variance → roughness widening) in the G-buffer write. Tria already samples with explicit gradients there.

**Render scale:** 0.75 on Low, with plain bilinear stretch in Display.
- He'd keep native 1080p and cut effects instead.
- If you keep a lower scale, prefer one that **integer-scales**, or at least run FXAA/SMAA *after* the upscale.

### 15. Textures — ⚠️
- BC1/BC3 for colour and data, **BC5 for normals** (`wgpu/texture.som:8-13`).
- He calls BC5 expensive for what it holds and prefers BC7 for normals (§6). There's no BC7 encoder, though, so BC5 is reasonable.
- **BC textures are created as UNORM, and colour is linearized in the shader with `pow(2.2)`.** Filtering and mip averaging therefore happen in gamma space. Use the `*_SRGB` BC formats so the hardware linearizes before filtering.
- **Opacity masks** are a separate RGBA8 texture (`scene.som:988-1001`). He'd use **BC4** (single channel): 1/8 the size, and cheaper for any future masked shadow/depth pass.

### 16. Noise — ❌
- IGN (`noise::per_frame`, `noise::pair`) drives PCSS, GTAO, SSAO, RTAO, RT bounce, RT reflections, SSR, froxels and the output dither. There is **no blue noise and no Bayer** in `rndr`.
- His table (§14):
  - **Bayer** for spatially denoised effects;
  - **blue noise** for self-temporally-accumulated ones (GTAO, RT GI/reflections, SSS);
  - **white noise** for motion blur;
  - **IGN never**.
- A 64×64×(16–64) spatio-temporal blue-noise texture is a drop-in for `noise::pair` in the accumulated passes. It converges faster and looks less patterned at a given history length.

### 17. Post — ⚠️
- **Tonemap:** AgX by default; ACES (Narkowicz) and Reinhard are options (`std/data/color.som:115-157`). He rejects all three (§16) and recommends the **GT/GT7 (Uchimura) curve**: linear midsection, toe, shoulder. It's about 10 lines; add it as `Tonemap::Gt` and compare.
- **Output gamma** is `pow(1/2.2)`, not the piecewise sRGB curve, so darks are slightly off.
- **Auto exposure:** a geometric mean of the full picture, after bloom and particles (`post/exposure.som`). He'd meter a **diffuse-only lighting buffer** (Fox Engine) so dark albedo, emissives and particles don't swing it. Tria has `output.direct` and `indirect.diffuse` separately before compose, so this is easy.
- **Bloom:** Dual Kawase, half-res, threshold on exposed value ✅ (§16: "Kawase bloom is the best looking").
- **None of the "tryhard" effects:** no motion blur, DOF, chromatic aberration or grain ✅. The vignette is optional and off by default.
- **UI** goes onto the swapchain after everything else, untouched by AA or tonemap ✅.

### 18. Particles — ⚠️
- **One instanced draw of all 65,536 slots every frame.** Dead ones collapse in the vertex shader (`realtime/effects/effects.som:158`). That's 262k vertices even with no particles alive. Draw only the live count: an indirect draw from the pool's atomic counter.
- **Full resolution and additive.** He'd render low-frequency effects (smoke, glows) at half res, with min/max depth and a depth-aware upsample (Fox Engine, §15).

### 19. Profiling — ✅
- Per-pass GPU timestamps in the F1 Performance panel, per-owner memory, and a `--profile` build with per-kernel counters.
- That's the "walk every pass with a ms budget" workflow he uses.
- Gap: `Display` and the UI aren't timed (`pipeline.som:81` default 0).

---

## What to do, in his priority order

Ordered by the impact he'd assign: what he'd call fake cost first, then stability, then polish.

| # | Change | Why (his reasoning) | Effort |
|---|---|---|---|
| 1 | **Stop redrawing all shadow maps every frame because the player exists.** Cache static casters; draw characters into a separate map or overlay. | "Static shadow caching is one of my favourite optimizations." Currently 4 cascades + local maps redraw the whole level per frame. | M |
| 2 | **Light culling** (tiled light lists, or raster light volumes) plus a finite default `range`. | Every pixel × every light (≤128) is the worst case of §7. | M |
| 3 | **Make per-frame-noise effects stable without TAA:** fixed PCSS rotation (blue noise or `noise::cell`), a fixed SSR start offset or SSR in the accumulator, an accumulated froxel halo. | "Every effect owns its temporal stability" (§14); default AA is FXAA, so these shimmer today. | S |
| 4 | **Specular AA at the source:** renormalize normal mips + Toksvig into roughness; geometric specular AA in the G-buffer write. | §13 step 4: the real fix for shimmer, not TAA. | S |
| 5 | **Shadow caster hygiene:** masked parts not cast as solid (exclude, or a masked draw), a per-material `casts_shadow` (floors off), per-cascade caster culling, back-face/front-face cull modes. | §8: "exclude floors", "expose cull mode per asset". | S–M |
| 6 | **Shrink the G-buffer:** reconstruct position from depth; RG16F motion only where needed; drop `triangle` if the realtime path doesn't need it. 72 → ~32 B/px. Then **RGBA16F / R8 intermediate images**. | §6: "compact G-buffer", "8-bit shadow masks"; every kernel is bandwidth-bound. | L |
| 7 | **SMAA 1x** as the default edge AA (or at least FXAA PC preset 39 / subpix off); TAA with a shorter history + a responsive mask for particles. | §13: "SMAA is the only viable morphological option"; long history = smear. | M |
| 8 | **Blue noise** instead of IGN in accumulated passes; **colour clamp / lamp-change reset** in `indirect::accumulated`. | §14 noise table; avoids 24-frame lag on torch on/off. | S |
| 9 | **GT7 tonemapper** option; sRGB BC formats; piecewise sRGB output; exposure from the diffuse-only buffer. | §16. | S |
| 10 | **Bake probe visibility** (depth moments) per level; drop per-pixel probe visibility rays. | §9: static game → precompute what doesn't change. | M |
| 11 | Burley on indirect diffuse; bent normals or specular occlusion on direct for characters. | §7. | S |
| 12 | Particles: draw only live ones (indirect draw); half-res low-frequency FX. | §15. | S–M |
| 13 | Frustum culling per material mesh; LODs if levels grow. | §5. | M |

**Where Tria is already ahead of most of what he criticizes:**
- Burley + multi-scatter BRDF.
- Vertex-only prepass that excludes masked meshes, with `Equal` in the base pass.
- Load-op clears only.
- Per-effect accumulation with frame TAA off by default.
- Vendor-agnostic RT fallback.
- No cubemap junk and no "tryhard" post.
- Kawase bloom.
- Per-pass GPU profiling.
