# Threat Interactive — Rendering Philosophy, Phase by Phase

A synthesis of all 35 Threat Interactive videos (through 2026-10-30), written in my own words from the auto-generated transcripts. Each claim links to the moment in the video where it's made (▶ mm:ss). The timestamps were found automatically by matching keywords against YouTube's word-timed captions, so each link lands at the point or up to about 30 seconds before it. A link reading "▶ video" means no confident match was found, so it opens the start of the video.

**Caveats.**
- **Numbers.** Auto-captions often drop the leading "0." from millisecond figures ("6 ms" is usually 0.6 ms). Corrected values are used here where the context makes them clear.
- **Scope.** This document describes *his* positions. Many are contested by other graphics programmers, and some (Nanite, hardware RT, Digital Foundry) are deliberately polemical.
- **Hardware.** All of his measurements are on a desktop **RTX 3060 12 GB at native 1080p, usually 60 Hz VSync** [▶ 1:51](https://youtu.be/ljWylilACdI?t=111).

**Explainer videos:** [videos/all-explainers.mp4](videos/all-explainers.mp4) has all six animations with chapters. Each one is also embedded in its section below.

---

## 1. Core philosophy

**Optimization means visual quality per millisecond, not just a smaller number.**
- An effect only counts as optimized if it looks good for its cost. A fast effect that looks bad is not optimized [▶ 3:32](https://youtu.be/ytUD8UkrY18?t=212) [▶ 2:17](https://youtu.be/ljWylilACdI?t=137).
- Making the image worse to gain frames (upscaling, aggressive VRS, noisier effects) is the opposite of optimization [▶ video](https://youtu.be/N6sLJhI_Fmg) [▶ 4:39](https://youtu.be/EFXWXRfaSPE?t=279).
- There is no such thing as "over-optimization". There is only optimization that costs a lot of effort because the engines lack workflows and tools [▶ 6:47](https://youtu.be/Q0yfz8GO9ic?t=407).
- Micro-savings stack: 0.1 ms recovered from a clear can be spent on better AA or lighting [▶ 13:02](https://youtu.be/SnNm7rSSvlg?t=782).

**"Fake optimization" and "temporal smear abuse".** This is the thesis the channel was founded on [▶ video](https://youtu.be/lJu_DgCHfx4).
- Modern pipelines render effects under-sampled, dithered or noisy and rely on frame-wide TAA (or an upscaler) to hide it. The FPS counter goes up, but nothing was optimized: the noise is smeared, not removed [▶ video](https://youtu.be/NxjhtkzuH9M) [▶ 5:35](https://youtu.be/0njXa-OknIs?t=335).
- He calls Unreal an engine "founded on temporal smear abuse" and kept alive by Fortnite [▶ 13:43](https://youtu.be/6Ov9GhEV3eE?t=823).
- He traces this to Brian Karis's TAA philosophy (infinite history accumulation), which he calls the "Karis gimped standard". DLSS is the most polished form of that standard, and FSR 1–3 failed because they copied it [▶ 6:17](https://youtu.be/5lDkHQ1bxG0?t=377) [▶ 0:57](https://youtu.be/xojL9MdxcRs?t=57).

**Targets.**
- Native **1080p (or 1440p) at a locked 60 FPS** on PS5/Series X-class hardware. Raise image quality with better AA, not with resolution [▶ 4:04](https://youtu.be/6Ov9GhEV3eE?t=244).
- 30 FPS on current consoles is unacceptable: it is choppy and hidden with motion blur [▶ 1:31](https://youtu.be/lJu_DgCHfx4?t=91).
- 8th-gen games ran near-photoreal at 60 FPS on about 2 TFLOPs. Today's roughly 13 TFLOP consoles are made to look weak by poor optimization [▶ video](https://youtu.be/lJu_DgCHfx4).
- Chasing 4K is brute force: 4K with competent AA samples about as well as 1080p with competent AA, at 4× the cost [▶ 7:54](https://youtu.be/xojL9MdxcRs?t=474).
- Series S should not set the visual standard [▶ 2:31](https://youtu.be/6Ov9GhEV3eE?t=151).
- Talk about FPS as milliseconds and always state target hardware and internal resolution [▶ 0:36](https://youtu.be/ljWylilACdI?t=36).

**Vendor-agnostic or worthless.**
- Image quality should come from deterministic pixel or compute shaders that every GPU and console can run. Proprietary methods (DLSS/DLAA, FSR4, XeSS, PSSR, Nvidia-only RT APIs, RTX Remix) should not be the baseline: "if it's proprietary, it's worthless" [▶ video](https://youtu.be/KEtb0punTHk) [▶ 17:32](https://youtu.be/5lDkHQ1bxG0?t=1052) [▶ 3:02](https://youtu.be/xojL9MdxcRs?t=182).
- He reads Nvidia's strategy as making graphics noisy enough to need temporal reconstruction, then selling the best temporal reconstructor [▶ 16:16](https://youtu.be/KEtb0punTHk?t=976).

**Realism is not the enemy of style.**
- "The market isn't tired of realism, it's tired of the deficiency of realism" [▶ 4:18](https://youtu.be/qZtNU-4yqtI?t=258).
- Art style is subjective, but shading accuracy is objective. The brain compares shading with real-world behavior, which is why Lambert-lit characters read as plastic or uncanny [▶ video](https://youtu.be/qZtNU-4yqtI).
- Once realism is cheap and easy, studios will compete on art direction and gameplay again [▶ 5:46](https://youtu.be/PhEIa5RtKVA?t=346).
- Heavy film grain, constant DOF, chromatic aberration, vignette and lens distortion are "tryhard" compensation for weak shading [▶ 0:25](https://youtu.be/Te9xUNuR-U0?t=25).

**Unreal Engine / Epic.**
- UE5's flagship systems (Nanite, Lumen, VSM, MegaLights, TSR) were designed for **Fortnite**: fully dynamic, destructible, with time of day. They are wrong for the "common use case" of a mostly static realistic game [▶ 16:12](https://youtu.be/lJu_DgCHfx4?t=972) [▶ 5:30](https://youtu.be/6Ov9GhEV3eE?t=330).
- Defaults matter: AAA studios leave engine defaults alone most of the time, so a bad default is Epic's responsibility [▶ video](https://youtu.be/Q0yfz8GO9ic).
- "It's source available, just modify it" is a weak defense. Unity has a far richer third-party graphics plugin market, while Unreal graphics changes need full engine forks [▶ 9:29](https://youtu.be/EFXWXRfaSPE?t=569).
- His answer is not to switch to Godot or Unity but to fix Unreal through a custom branch, as Nvidia's RTX branch and Embark did [▶ video](https://youtu.be/07UFu-OX1yI) [▶ video](https://youtu.be/Ls4QS3F8rJU).

**Judge in motion.**
- Still frames, slow pans and YouTube-compressed footage hide temporal artifacts. Upscaler "better than native" results are rigged, because native is always shown with bad TAA [▶ 8:39](https://youtu.be/lJu_DgCHfx4?t=519) [▶ 11:31](https://youtu.be/QAbEE9bLfBg?t=691).

---

## 2. How he analyzes a frame

- Capture one frame in a GPU debugger and walk through every draw and dispatch in order, noting render targets and formats, texture inputs, pixel invocations versus pixels that survive, and cost. Sum it into a millisecond budget and cross-check against GPU utilization [▶ 1:13](https://youtu.be/Te9xUNuR-U0?t=73) [▶ 1:25](https://youtu.be/2IeYOECebTA?t=85).
- Disable passes one at a time to get real costs, because debugger timings can be inflated by async compute [▶ 5:35](https://youtu.be/cugr_pRlRt0?t=335) [▶ 21:16](https://youtu.be/yxSrDAOB2xc?t=1276).
- **Cost model:** draw cost ≈ shaded pixel area × input bits (texture fetch). Pixel shading is texture- or memory-bound most of the time, so ALU math is nearly free and texture count is what matters [▶ 2:30](https://youtu.be/sjZX5u3I4rM?t=150) [▶ 2:17](https://youtu.be/T1MKlxM04L4?t=137).
- **Per-draw benchmarks:**
  - An optimized deferred draw costs about 1 µs per 1,000 pixels; a tiny draw has a 9–15 µs floor.
  - Typical base-pass draws cost 15–25 µs; KCD2 averages 6–8 µs, the lowest he has measured [▶ video](https://youtu.be/Q0yfz8GO9ic) [▶ 2:22](https://youtu.be/SYUL1tt_olk?t=142).
- **Reference frames** (3060, 1080p):

| Game | Frame / GPU use |
|---|---|
| Need for Speed 2015 | 9.12 ms, about 51% GPU at 60 FPS |
| Days Gone | 8.9 ms median, at most 67% GPU |
| MGSV: The Phantom Pain | under 11 ms, usually under 50% GPU |
| Half-Life: Alyx | 6.36 ms, 37% GPU, with 4× MSAA |
| Alan Wake 2 | about 19 ms |

  Sources: [▶ 0:52](https://youtu.be/Te9xUNuR-U0?t=52) [▶ 1:25](https://youtu.be/2IeYOECebTA?t=85) [▶ 19:27](https://youtu.be/aB5qxp6SPPQ?t=1167) [▶ 19:30](https://youtu.be/jNR5EiqA05c?t=1170) [▶ 6:47](https://youtu.be/0njXa-OknIs?t=407)
- **Frame-start overhead to watch:**
  - Pointless dispatches: Jedi Survivor has about 400, SH2R about 95 [▶ 6:22](https://youtu.be/07UFu-OX1yI?t=382).
  - Excess buffer copies: AW2 has about 100 per frame [▶ 1:15](https://youtu.be/0njXa-OknIs?t=75).
  - Stock UE runs about 0.6 ms of start-of-frame compute [▶ 0:13](https://youtu.be/T1MKlxM04L4?t=13).

---

## 3. Render-target clears

- **Clear only what must be cleared.**
  - Depth/stencil is required, because hardware Z depends on it.
  - G-buffers that get fully overwritten never need clearing.
  - Only partially written targets do (emissive, dual-normal/skin, MSAA coverage).
  - NFS 2015 and Crysis 3 clear only depth/stencil [▶ 8:10](https://youtu.be/SnNm7rSSvlg?t=490) [▶ 0:59](https://youtu.be/ElBUUMi_L5c?t=59).
- **Never clear with a full-screen quad or triangle.** A hardware clear is always faster. Crysis 3 clears its shadow atlas with a quad at about 10× the cost [▶ 3:58](https://youtu.be/ElBUUMi_L5c?t=238) [▶ 10:41](https://youtu.be/SnNm7rSSvlg?t=641).
- **"Hijack clear":** have a shader that already writes a full-screen output also write clear values into the next frame's targets, almost for free [▶ 10:12](https://youtu.be/SnNm7rSSvlg?t=612).

---

## 4. Depth prepass & visibility

<video src="videos/PartialPrepass.mp4" controls width="800"></video>

[▶ PartialPrepass.mp4](videos/PartialPrepass.mp4)

**Why it exists.** Fixed-function hardware Z-testing rejects hidden pixels almost for free. A prepass hands the base pass final depth so expensive materials are shaded only once [▶ 5:03](https://youtu.be/Q0yfz8GO9ic?t=303) [▶ 17:10](https://youtu.be/SnNm7rSSvlg?t=1030).

**His prescription: a *partial*, pure-depth prepass.**
- **Include:** large, close, non-alpha-tested occluders such as terrain, walls and big props, chosen by screen-size sorting [▶ 2:29](https://youtu.be/SxCMaTEoBoI?t=149) [▶ 1:30](https://youtu.be/aB5qxp6SPPQ?t=90).
- **Exclude:** small objects, distant objects, holey meshes (wires, gratings) and everything alpha-tested. These give poor occlusion for the quad overdraw they cost [▶ 18:11](https://youtu.be/QAbEE9bLfBg?t=1091).
- **Budget:** about **0.3 ms** at 1080p on a 3060. Half-Life: Alyx does a non-alpha-tested prepass of dense urban scenes in about that [▶ 27:01](https://youtu.be/SnNm7rSSvlg?t=1621) [▶ 2:39](https://youtu.be/jNR5EiqA05c?t=159).
- **Must be vertex-only.** No textures and no pixel-shader outputs.
  - UE's default prepass writes velocity from a pixel shader. Moving that write to the base pass costs +1.6% there and makes the prepass **28.5% faster** [▶ 3:04](https://youtu.be/Q0yfz8GO9ic?t=184).
  - Crysis 3 writing normals and roughness in its prepass is a no-go [▶ 1:23](https://youtu.be/ElBUUMi_L5c?t=83).
- **Shade prepassed objects *last* in the base pass,** so they benefit from all the depth written by everything else [▶ 2:08](https://youtu.be/aB5qxp6SPPQ?t=128) [▶ 23:08](https://youtu.be/yxSrDAOB2xc?t=1388).
- **Measured wins:**
  - Forcing a partial prepass in the compute-RT demo gave +7% for the whole scene (about 1 ms) [▶ 23:16](https://youtu.be/yxSrDAOB2xc?t=1396).
  - Excluding alpha-tested draws would make Warframe's prepass 57% faster [▶ 6:35](https://youtu.be/Xh0NsyJgh2g?t=395).
- **Base-pass ordering:** close alpha-tested content first (it lays down depth), then small non-prepassed geometry, then remaining alpha-tested content, then prepassed content last [▶ 29:38](https://youtu.be/SnNm7rSSvlg?t=1778).

**No-gos.**
- **Alpha-tested foliage in the prepass.** Per-pixel texture sampling makes the prepass cost nearly as much as the base pass, so you pay twice.
  - Crysis 3's foliage prepass doubled under MSAA.
  - Base-pass-only alpha-tested draws were 13–40% cheaper [▶ 2:41](https://youtu.be/SxCMaTEoBoI?t=161) [▶ 19:50](https://youtu.be/SnNm7rSSvlg?t=1190).
- **KCD2 prepasses *only* foliage.** That is backwards; it should have prepassed terrain [▶ 4:39](https://youtu.be/SYUL1tt_olk?t=279).
- **Full prepasses over 1 ms** (Days Gone, Jedi Survivor, AW2's re-render of last frame's geometry) [▶ video](https://youtu.be/0njXa-OknIs) [▶ 16:10](https://youtu.be/QAbEE9bLfBg?t=970).
- **Features that force a full prepass:**
  - UE D-buffer decals [▶ 13:25](https://youtu.be/Q0yfz8GO9ic?t=805).
  - UE5 virtual textures [▶ 9:15](https://youtu.be/Ls4QS3F8rJU?t=555).
  - Nanite's culling dependencies [▶ 4:21](https://youtu.be/Ls4QS3F8rJU?t=261).
- **BC3 (albedo + alpha) for cutout masks.** That fetches twice the needed data; use BC4 opacity instead [▶ 6:48](https://youtu.be/Xh0NsyJgh2g?t=408).

**Occlusion and culling.**
- **Artist-placed culling planes** on walls, floors and ceilings for CPU culling of distant objects [▶ video](https://youtu.be/QAbEE9bLfBg).
- **Low-poly proxies for occlusion queries** (The Callisto Protocol builds Hi-Z in about 48 µs) [▶ video](https://youtu.be/T1MKlxM04L4).
- **Frustum-cull shadow casters that can't reach the view** (KCD2 grass behind the camera) [▶ 7:38](https://youtu.be/SYUL1tt_olk?t=458).

---

## 5. Geometry, LODs & Nanite

<video src="videos/QuadOverdraw.mp4" controls width="800"></video>

[▶ QuadOverdraw.mp4](videos/QuadOverdraw.mp4)

**Quad overdraw, not triangle count, is the metric.**
- GPUs shade 2×2 pixel quads, so small or thin triangles waste 25–75% of each quad, and neighbors re-invoke the same quads [▶ 2:20](https://youtu.be/M00DGjAP-mU?t=140) [▶ 34:07](https://youtu.be/SnNm7rSSvlg?t=2047).
- Temporal aliasing (crawl and shimmer) correlates with overdraw: fix overdraw and you need less TAA [▶ 4:04](https://youtu.be/M00DGjAP-mU?t=244).
- Use **"max area" topology**: triangles that maximize full-quad coverage, even at a higher triangle count, instead of zigzag strips. MSAA multiplies the waste of bad topology [▶ 7:23](https://youtu.be/jNR5EiqA05c?t=443).
- For round silhouettes, use edge-only (silhouette) tessellation plus quad-friendly interiors. For thin parts like grating beams, use alpha-tested LODs instead of geometry [▶ 19:33](https://youtu.be/QAbEE9bLfBg?t=1173).

**LODs and transitions.**

<video src="videos/DitherLOD.mp4" controls width="800"></video>

[▶ DitherLOD.mp4](videos/DitherLOD.mp4)

- Traditional hand-made or high-quality generated LODs that collapse sub-pixel detail with distance [▶ 10:42](https://youtu.be/M00DGjAP-mU?t=642).
- Unreal's auto-LOD ignores UVs and topology [▶ video](https://youtu.be/UHBBzHSnpwA).
- Transitions:
  - Use fast **ordered (Bayer) dither** with a jittered, two-position pattern that 60 Hz persistence blends.
  - Make transitions time-based, not tied to camera movement.
  - Shadow-map LODs must dither in sync with the main view, because shadow pops "destroyed" KCD2 [▶ 34:41](https://youtu.be/SnNm7rSSvlg?t=2081) [▶ 17:44](https://youtu.be/SYUL1tt_olk?t=1064).
  - Geomorphing (Rainbow Six Siege) is also endorsed [▶ 3:17](https://youtu.be/NxjhtkzuH9M?t=197).
- **Draw calls:** solve them with instancing and LOD-aware mesh merging, not with Nanite [▶ 7:37](https://youtu.be/M00DGjAP-mU?t=457).

**Nanite: "fundamentally anti-performance" for games** [▶ video](https://youtu.be/Q0yfz8GO9ic).
- **Hardware Z.** The software rasterizer has no hardware Z-test. Hidden geometry behind a Nanite mesh costs about as much as visible geometry, versus near-zero with hardware Z [▶ 4:14](https://youtu.be/Q0yfz8GO9ic?t=254).
- **Leaky culling.** Cluster culling always leaks; holes break cluster bounds [▶ video](https://youtu.be/Q0yfz8GO9ic).
- **Material shading.** Materials shade as if on unoptimized dense meshes [▶ 1:49](https://youtu.be/c3zZtVBspzU?t=109).
- **Head-to-head tests:**
  - A 6M-triangle 8th-gen scene ran **50% faster without Nanite**, even with no LODs and no culling [▶ 1:09](https://youtu.be/M00DGjAP-mU?t=69).
  - In UE 5.5, Nanite shades materials about 34% slower than the quad-overdraw ratio would predict [▶ 18:15](https://youtu.be/EFXWXRfaSPE?t=1095).
- **Myths.** "No LOD pop" is false: shadows, skeletal meshes, foliage and world partition still pop. Disk savings don't matter if the game can't hold resolution and frame rate [▶ 12:26](https://youtu.be/lJu_DgCHfx4?t=746).
- **Sub-pixel aliasing.** Sub-pixel geometric detail replaces mip-filtered texture detail, creating aliasing that only heavy TAA hides, and that TAA then blurs away the detail [▶ video](https://youtu.be/lJu_DgCHfx4).
- **The one legit use.** A lean visibility buffer *only* for inherently quad-hostile thin geometry such as wires or distant foliage, without Nanite's streaming and compression baggage [▶ 20:12](https://youtu.be/QAbEE9bLfBg?t=1212) [▶ 11:16](https://youtu.be/2IeYOECebTA?t=676).

**Micro-detail via shaders, not polygons.**
- Days Gone writes a mip-filtered depth micro-detail target that SSAO and screen-space shadows can use, at no noticeable cost. Its "shader illusions" give Nanite-level detail for a fraction of the cost [▶ 5:32](https://youtu.be/2IeYOECebTA?t=332).
- Parallax occlusion mapping is preferred over micropolygons [▶ 0:45](https://youtu.be/EFXWXRfaSPE?t=45).

**Foliage geometry.**
- Close LODs use geometry cut tight to the alpha mask; far LODs use fewer vertices (Days Gone) [▶ 11:06](https://youtu.be/2IeYOECebTA?t=666).
- Wind belongs in the **vertex shader**. AW2's bone-skinned foliage costs about 0.6 + 1.6 ms [▶ 1:40](https://youtu.be/0njXa-OknIs?t=100).
- Micropolygon foliage is a dead end [▶ 11:07](https://youtu.be/Q0yfz8GO9ic?t=667).

---

## 6. G-buffer, materials & texture packing

**Deferred, done right.**
- Deferred isn't slow; it's usually done wrong. In Warframe the deferred base pass beat the old forward pass [▶ 7:33](https://youtu.be/Xh0NsyJgh2g?t=453).
- He prefers deferred for his reference pipeline because it allows a partial prepass, while Forward+ usually needs a full one [▶ 2:37](https://youtu.be/SxCMaTEoBoI?t=157) [▶ 27:10](https://youtu.be/SnNm7rSSvlg?t=1630).
- He still calls Forward+ underrated:
  - Detroit: Become Human and Half-Life: Alyx prove forward with MSAA works.
  - UE's forward path is a crippled Forward+ (about 4 shadowed lights) [▶ 7:32](https://youtu.be/N6sLJhI_Fmg?t=452).

**Formats.**
- 32-bit reverse-Z depth [▶ 30:52](https://youtu.be/SnNm7rSSvlg?t=1852).
- RGB10A2 normals, with the 2 bits used as flags. RG16 or RGBA16 normals are waste [▶ 31:01](https://youtu.be/SnNm7rSSvlg?t=1861).
- **Keep the G-buffer compact.**
  - Days Gone uses three 32-bit targets with bit-packing, versus stock UE's four [▶ 14:16](https://youtu.be/sjZX5u3I4rM?t=856).
  - Fox Engine keeps albedo *out* of the lighting inputs and blends it in at the resolve, saving 24 bits per light [▶ 4:53](https://youtu.be/aB5qxp6SPPQ?t=293).
- **Material IDs index lookup tables.** Fox Engine derives specular color and BRDF parameters from a per-pixel ID, so an 8-bit channel stands in for 24-bit specular [▶ 1:13](https://youtu.be/aB5qxp6SPPQ?t=73).
- Use the specular/IOR input. UE's docs discourage touching it, which flattens material variety [▶ 4:23](https://youtu.be/aB5qxp6SPPQ?t=263).
- His proposed **Dual Material Profile** ID: points to a pre-made material pair (e.g. paint over iron) so weathering blends physically [▶ 32:47](https://youtu.be/SnNm7rSSvlg?t=1967).
- **Shadow masks** should be 8-bit (R8, as in Callisto). UE's 32-bit mask "blows" the texture-bound lighting pass [▶ 12:03](https://youtu.be/sjZX5u3I4rM?t=723).
- **Velocity and emissive** are written **in the base pass**: about 0.02 ms there, versus about 0.35 ms for Warframe's separate pass. Never re-render geometry for them [▶ 7:44](https://youtu.be/Xh0NsyJgh2g?t=464) [▶ 9:32](https://youtu.be/ytUD8UkrY18?t=572).
- **Avoid heavily compressed G-buffers** (17-bit normals, 16-bit albedo) when using MSAA. Crysis 3's packing tints MSAA edges green and purple [▶ 4:19](https://youtu.be/SxCMaTEoBoI?t=259).

**Decals.**
- Mesh decals drawn over finished geometry (Frostbite, CryEngine, Fox Engine), writing every G-buffer channel except shading-model ID [▶ 38:41](https://youtu.be/SnNm7rSSvlg?t=2321) [▶ 13:08](https://youtu.be/Q0yfz8GO9ic?t=788).
- No D-buffer decals: they need a full prepass and extra memory, and are dithered and TAA-dependent [▶ 9:08](https://youtu.be/ljWylilACdI?t=548).

**Texture count and block compression.**
- Aim for **2–3 textures per material** (at most 4) [▶ 8:09](https://youtu.be/jNR5EiqA05c?t=489) [▶ 21:18](https://youtu.be/SYUL1tt_olk?t=1278).
- Bloated materials are a main cost driver:
  - Oblivion Remastered: 8–10 textures [▶ 15:23](https://youtu.be/Q0yfz8GO9ic?t=923).
  - Dead Space Remake: 21 extra global textures bound to every draw, giving about a 4 ms base pass [▶ 1:54](https://youtu.be/ytUD8UkrY18?t=114).
- **Packing:**
  - Two-channel normals with Z reconstructed in the shader.
  - AO, cavity and specular combined into one channel.
  - Opacity in its own **BC4** so depth and shadow passes fetch only that [▶ 6:40](https://youtu.be/N6sLJhI_Fmg?t=400) [▶ 2:04](https://youtu.be/SYUL1tt_olk?t=124).
- **Formats:**
  - **BC1** is extremely efficient for color.
  - **BC5** is "expensive" for what it holds.
  - **BC7** costs about as much as near-uncompressed data, so use it deliberately, e.g. normals plus one correlated channel.
  - (Dead Space Remake's own texture-packing study) [▶ 3:14](https://youtu.be/sjZX5u3I4rM?t=194) [▶ video](https://youtu.be/T1MKlxM04L4).
- **Automate packing at build time** so artists supply plain texture sets (the Dead Space Remake workflow) [▶ 1:51](https://youtu.be/sjZX5u3I4rM?t=111).
- Bake per-object textures with mip streaming instead of runtime multi-layer blending [▶ video](https://youtu.be/Q0yfz8GO9ic).
- Neural texture compression is premature while block compression is under-explored [▶ 6:56](https://youtu.be/sjZX5u3I4rM?t=416).

---

## 7. Deferred lighting & BRDFs

<video src="videos/StencilLighting.mp4" controls width="800"></video>

[▶ StencilLighting.mp4](videos/StencilLighting.mp4)

**Stencil-volume lighting is the most efficient architecture.**
- Rasterize each light's volume into stencil, then shade only the tagged pixels [▶ 7:56](https://youtu.be/cugr_pRlRt0?t=476) [▶ 10:33](https://youtu.be/Xh0NsyJgh2g?t=633).
- Fox Engine, Crysis 3 and Days Gone do this. UE5 does not stencil its lighting draws to light bounds, making it at least 4× slower than Fox in his test [▶ 13:53](https://youtu.be/aB5qxp6SPPQ?t=833).
- Fit light bounds tightly to geometry: fewer shaded pixels, better occlusion queries [▶ 7:35](https://youtu.be/T1MKlxM04L4?t=455).
- **Split lighting by resource need.** Run one stenciled full-screen lighting draw per shading model (Days Gone), so only skin pixels pay for skin inputs. Callisto's skin inputs add about 240 bits to every lit pixel when skin covers about 4% of the screen [▶ video](https://youtu.be/sjZX5u3I4rM).
- **Clustered/tiled compute lighting** measured slower per light-pixel in every case. Warframe's clustered path pays full cost even with zero lights [▶ video](https://youtu.be/Xh0NsyJgh2g).
  - Exception: Black Ops III's tile-classified compute permutations, which he flags for research [▶ video](https://youtu.be/cugr_pRlRt0).
- **Lighting buffers in RGBA16.** RG11B10 loses precision on skin [▶ 54:01](https://youtu.be/SnNm7rSSvlg?t=3241).

**BRDF: Lambert is the root of the "Unreal look".**
- Lambert diffuse lacks grazing retroreflection, diffuse Fresnel and a smooth terminator when compared with measured (MERL) materials [▶ 1:27](https://youtu.be/qZtNU-4yqtI?t=87).
- Better diffuse models, in rising order: Oren-Nayar (Ryse, viable even on PS3), Chan, Burley/Disney (Frostbite NFS 2015, Gran Turismo), and The Callisto Protocol's extended BRDF [▶ video](https://youtu.be/qZtNU-4yqtI).
- Lighting is texture-bound, so richer BRDF math is essentially free [▶ 12:31](https://youtu.be/sjZX5u3I4rM?t=751).
- Substrate (BSDF layering) can't fix a bad base BRDF [▶ 9:57](https://youtu.be/qZtNU-4yqtI?t=597).
- Pair the BRDF with photographic validation and **bent normals** for specular occlusion; this stops "specular glow" on faces, eyes and teeth [▶ 4:13](https://youtu.be/N6sLJhI_Fmg?t=253) [▶ video](https://youtu.be/PhEIa5RtKVA).

**Subsurface scattering.**
- Crysis 3-style stencil-tested pixel-shader SSS: about 3× faster than Callisto's, targeting about 0.3 ms in gameplay [▶ 55:39](https://youtu.be/SnNm7rSSvlg?t=3339).
- No half-res SSS unless the upscale is ID- and depth-aware (SH2R gets this wrong) [▶ 54:16](https://youtu.be/SnNm7rSSvlg?t=3256).

---

## 8. Shadows

**Shadow maps are cheap, if you don't butcher them.**
- NFS 2015 renders 24 × 512² shadow maps in about 1.95 ms [▶ 7:07](https://youtu.be/Te9xUNuR-U0?t=427).
- RT shadows only look better because raster shadows were neglected [▶ 7:44](https://youtu.be/PhEIa5RtKVA?t=464).
- **Exclude floors and terrain from shadow casting.** This is his most repeated shadow tip.
  - It halves Callisto's shadow cost [▶ 4:54](https://youtu.be/T1MKlxM04L4?t=294).
  - E33's 2 ms of shadows is about 3× Days Gone's and Half-Life: Alyx's, which look better [▶ 6:04](https://youtu.be/Ls4QS3F8rJU?t=364).
- **Cull mode per asset.** Expose front/back-face shadow culling to artists. Front-face culling fixes acne and excludes floors but loses facial detail [▶ video](https://youtu.be/aB5qxp6SPPQ).
- **Cache static shadows** and redraw only dynamic casters. Black Ops III restores static content with a compute copy; he calls this one of his favorite optimizations [▶ 6:01](https://youtu.be/cugr_pRlRt0?t=361).
- **Never copy high-resolution shadow maps** to add dynamic objects; draw the character into its own map instead [▶ 5:02](https://youtu.be/T1MKlxM04L4?t=302).

**Resolution and density.**
- **"1080p + 8%" rule:** shadow texel density slightly above screen density (Days Gone).
  - Cap maps at 2048²; shrink them with light distance [▶ video](https://youtu.be/SnNm7rSSvlg).
  - Alternatively, about 30% more area than Days Gone's ~1100² cascades [▶ video](https://youtu.be/N6sLJhI_Fmg).
- **Perspective shadow maps.** Fit the shadow frustum and FOV to the player's view instead of brute-forcing resolution [▶ 39:21](https://youtu.be/SnNm7rSSvlg?t=2361) [▶ 9:32](https://youtu.be/PhEIa5RtKVA?t=572).
- **Dedicated character shadow maps** from local lights (Detroit, Ryse), well under 1 ms on 9th gen [▶ 12:18](https://youtu.be/N6sLJhI_Fmg?t=738).
- **Cascades:** about four with good distance ratios (Days Gone).
  - Crysis 3's six cost about 1.2–1.3 ms; his target is half that [▶ 46:00](https://youtu.be/SnNm7rSSvlg?t=2760).
  - Far cascades should use **distance-field shadows** or a foliage impostor atlas, not thousands of alpha-tested draws [▶ 7:58](https://youtu.be/SYUL1tt_olk?t=478) [▶ 7:55](https://youtu.be/2IeYOECebTA?t=475).

**Softening.**
- Keep shadows **barely softened with perfect biasing**. Heavy softening leaks light and costs more than extra resolution [▶ 43:46](https://youtu.be/SnNm7rSSvlg?t=2626) [▶ 9:24](https://youtu.be/sjZX5u3I4rM?t=564).
- Noisy pseudo-soft shadows cleaned up by TAA are "textbook fake optimization" (Warframe) [▶ 3:23](https://youtu.be/Xh0NsyJgh2g?t=203).
- At distance, switch to noiseless screen-space shadows [▶ 44:30](https://youtu.be/SnNm7rSSvlg?t=2670).

**Screen-space / contact shadows.**
- Use for sun shadows and micro-detail, configured *not* to depend on TAA.
- Bend Studio's open-source implementation is the reference; Unreal's port is "butchered" [▶ 21:12](https://youtu.be/Q0yfz8GO9ic?t=1272) [▶ 0:33](https://youtu.be/j13r9PzvgjQ?t=33).
- Black Ops III stencils them to faces for tens of microseconds [▶ 7:24](https://youtu.be/cugr_pRlRt0?t=444).

**No-gos.**
- VSMs: noise-based softening needs TAA and depends on Nanite [▶ 17:07](https://youtu.be/Q0yfz8GO9ic?t=1027).
- UE's cascaded shadow maps are poorly distributed [▶ 11:26](https://youtu.be/N6sLJhI_Fmg?t=686).
- No distance fade on UE lights [▶ 13:46](https://youtu.be/2IeYOECebTA?t=826).
- A "Low" preset that removes shadows entirely [▶ 11:26](https://youtu.be/07UFu-OX1yI?t=686).
- Over 100 shadow-casting lights with huge ranges [▶ 2:01](https://youtu.be/UHBBzHSnpwA?t=121).

---

## 9. Global illumination & sky

**Static or mostly static game? Precompute.**
- Bake memory-efficient **probe/voxel "hints"** and relight them dynamically. 8th-gen open worlds did this with time of day and weather [▶ video](https://youtu.be/lJu_DgCHfx4) [▶ video](https://youtu.be/KEtb0punTHk).
- Lightmaps are the *wrong* baked answer: VRAM, leaks, poor interactivity. UE offering only lightmaps is why baked lighting gets mocked [▶ 51:11](https://youtu.be/SnNm7rSSvlg?t=3071) [▶ 4:51](https://youtu.be/6Ov9GhEV3eE?t=291).
- **Reference systems:**
  - **Days Gone:** baked probes relit by the sun shadow map, updates amortized over frames, about 0.6 ms, and at least 5× faster than RT DDGI setups [▶ video](https://youtu.be/2IeYOECebTA) [▶ 12:43](https://youtu.be/EFXWXRfaSPE?t=763).
  - **The Division:** G-buffer cubemap probes with precomputed visibility, giving dynamic bounce light on base PS4 [▶ 11:26](https://youtu.be/6Ov9GhEV3eE?t=686).
  - **MGSV:** SH sets interpolated by time of day, with half-res diffuse plus a bilateral upscale [▶ video](https://youtu.be/6Ov9GhEV3eE).
  - **Ghost of Tsushima:** traces the sun shadow map to stop indoor specular leaking [▶ 12:01](https://youtu.be/6Ov9GhEV3eE?t=721).
  - **Dead Space Remake:** half-res 3D-texture GI, "at least 2000% faster" than Lumen/SVOGI-class systems [▶ 6:18](https://youtu.be/ytUD8UkrY18?t=378).
  - Radiance cascades and DDGI are acceptable, provided their missing AO, indirect shadows and rough specular are filled in [▶ video](https://youtu.be/6Ov9GhEV3eE).
- **Budget:** indirect lighting **≤2 ms, noiseless**. Jedi Survivor spends about 6 ms on GI in a mostly static game [▶ 22:05](https://youtu.be/QAbEE9bLfBg?t=1325).
- **Workflow argument:** run a dynamic or even RT version of the baked system *in the editor* for fast iteration, and ship the baked one [▶ 52:13](https://youtu.be/SnNm7rSSvlg?t=3133).
- Don't implement reflective shadow maps. Existing shadow maps plus baked data give the same for free [▶ 50:05](https://youtu.be/SnNm7rSSvlg?t=3005) [▶ 0:54](https://youtu.be/ElBUUMi_L5c?t=54).

**Lumen: "fundamentally broken"** [▶ 1:13](https://youtu.be/Ls4QS3F8rJU?t=73).
- Smears and flickers even in static scenes, smears light across faces when the camera turns, and is unusable without TAA [▶ 5:58](https://youtu.be/07UFu-OX1yI?t=358) [▶ 10:04](https://youtu.be/6Ov9GhEV3eE?t=604).
- About 3.4–3.8 ms in typical scenes [▶ 9:32](https://youtu.be/6Ov9GhEV3eE?t=572).
- UE 5.6's touted gains were mostly *hardware* Lumen, while software Lumen (what 60 FPS games use) barely moved [▶ 21:50](https://youtu.be/Q0yfz8GO9ic?t=1310).
- Credit where due: Lumen's short-range AO became nearly free, as he predicted [▶ video](https://youtu.be/Q0yfz8GO9ic).

**Sky and clouds.**
- UE 5.5 volumetric clouds are about 5 ms and more than 800% slower than 5.4 [▶ 0:01](https://youtu.be/6Ov9GhEV3eE?t=1).
- Good references:
  - MGSV: dome mesh, Bayer dithering, under 1 ms [▶ 3:00](https://youtu.be/ljWylilACdI?t=180).
  - KCD2: AA-independent temporal clouds [▶ video](https://youtu.be/ljWylilACdI).
  - GT7: the target for sky presentation [▶ 1:02:07](https://youtu.be/SnNm7rSSvlg?t=3727).
- Don't overpower the skylight; KCD2 drowns its bounce light [▶ 19:40](https://youtu.be/SYUL1tt_olk?t=1180).

---

## 10. Ambient occlusion

- Fix SSAO's classic faults:
  - **halos** around characters;
  - **noise**;
  - **no normal input**;
  - not being **light-aware** (AO shouldn't apply in direct light) [▶ 6:05](https://youtu.be/6Ov9GhEV3eE?t=365).
- **HBAO-style** at small scale is the reference: NFS 2015 at quarter-res interleaved, about 0.8 ms, stable without TAA [▶ 4:57](https://youtu.be/Te9xUNuR-U0?t=297). Combine it with a separate large-scale AO, as MGSV did (HBAO+ plus a second pass) [▶ 16:13](https://youtu.be/N6sLJhI_Fmg?t=973).
- **GTAO is overrated.** Its "matches RTAO" claim compares against screen-space ground truth, and it halos [▶ video](https://youtu.be/N6sLJhI_Fmg).
- Sample with **Bayer patterns** (MXAO) so a cheap spatial denoise works. Merge the final blur, upscale and composite into one draw [▶ 7:17](https://youtu.be/6Ov9GhEV3eE?t=437) [▶ 0:31](https://youtu.be/Xh0NsyJgh2g?t=31).
- If AO needs temporal smoothing, give it **its own** small temporal component in its own buffer, never frame-wide TAA (the AW2 example) [▶ 13:27](https://youtu.be/0njXa-OknIs?t=807).
- **No-gos:**
  - UE's SSAO ("terribly incompetent") [▶ 12:34](https://youtu.be/Ls4QS3F8rJU?t=754).
  - SSDO (Crysis 3, KCD2) [▶ 2:00](https://youtu.be/ElBUUMi_L5c?t=120).
  - Half-res AO without normals (Dead Space Remake) [▶ 3:32](https://youtu.be/ytUD8UkrY18?t=212).

---

## 11. Reflections

- **Reference SSR:** Frostbite's stochastic SSR (NFS 2015, about 0.8 ms).
  - It gives roughness-correct scattering and view-angle elongation.
  - Forcing it to native resolution costs almost nothing, and it works without TAA [▶ video](https://youtu.be/Te9xUNuR-U0) [▶ 11:51](https://youtu.be/0njXa-OknIs?t=711).
  - **Detroit's SSR** is the gold standard: no ghosting and no TAA [▶ 8:37](https://youtu.be/ytUD8UkrY18?t=517).
- Self-denoised effects should use **blue noise** sampling; ordered patterns aren't temporally consistent, and UE's interleaved gradient noise SSR leaves noise [▶ 8:06](https://youtu.be/ytUD8UkrY18?t=486).
- **Cubemaps:** bad cubemaps hurt realism more than none. Most of Callisto's RT-reflection "win" was just disabling bad cubemaps [▶ 7:19](https://youtu.be/PhEIa5RtKVA?t=439) [▶ 24:53](https://youtu.be/yxSrDAOB2xc?t=1493).
- He wants cubemaps replaced by a cheap traced fallback [▶ 11:37](https://youtu.be/Te9xUNuR-U0?t=697).
- **His layered plan:**
  1. SSR first.
  2. Then half-res *software* tracing against simplified, vertex-colored world proxies: big chunky objects, merged when static, emissives always included.
  3. Avoid hardware-RT vendor lock-in.

  [▶ 3:30](https://youtu.be/Ls4QS3F8rJU?t=210) [▶ 53:24](https://youtu.be/SnNm7rSSvlg?t=3204)
- Apply SSR and ambient specular with stencil tests. Merge separable smoothing passes into compositing (as Crysis 3 does) [▶ 10:06](https://youtu.be/Xh0NsyJgh2g?t=606) [▶ video](https://youtu.be/ElBUUMi_L5c).

---

## 12. Ray tracing

- RT is "just an information-retrieval technique." Its cost scales with what it retrieves; it isn't inherently realistic. Reserve it for cases with no raster alternative, mostly dynamic objects [▶ 4:33](https://youtu.be/KEtb0punTHk?t=273) [▶ 7:16](https://youtu.be/0njXa-OknIs?t=436).
- **Butchered rasterization sells RT.** Games skip years of non-RT research so RT wins comparisons. RTGI is shown against plain skylight plus outdated SSAO, and RE9 weakened its raster path to sell path tracing [▶ video](https://youtu.be/PhEIa5RtKVA) [▶ 19:40](https://youtu.be/SYUL1tt_olk?t=1180) [▶ 10:16](https://youtu.be/xojL9MdxcRs?t=616).
- **Hardware RT is a "scam".** Vendor-agnostic compute RT is viable.
  - A compute-RT demo ran about 3× faster than Epic/Nvidia's Star Wars RT demo, whose reflections cost 8 ms at quarter resolution [▶ 25:46](https://youtu.be/yxSrDAOB2xc?t=1546) [▶ video](https://youtu.be/yxSrDAOB2xc).
  - He released an open-source DX11 compute RT shadow project matching the 3060's hardware RT shadows in UE5 [▶ 12:49](https://youtu.be/Xh0NsyJgh2g?t=769).
- **Trace resolution:** about 70% of native or checkerboard, with blue-noise sampling. Quarter-pixel tracing needs about 4 frames to converge, which never happens in play [▶ 24:12](https://youtu.be/yxSrDAOB2xc?t=1452).
- **Path tracing** is decades from being affordable, clean, low-latency and vendor-neutral. A 4080 needs DLSS Performance plus frame generation [▶ 0:56](https://youtu.be/EFXWXRfaSPE?t=56).

---

## 13. Anti-aliasing (his most important topic)

<video src="videos/MSAACoverage.mp4" controls width="800"></video>

[▶ MSAACoverage.mp4](videos/MSAACoverage.mp4)

**Principles.**
- AA is not blur. It should increase *current-frame* sampling, not average past frames into the present [▶ 6:12](https://youtu.be/0njXa-OknIs?t=372) [▶ 13:51](https://youtu.be/jNR5EiqA05c?t=831).
- Pixel "crispness" at native resolution is a feature. Judge AA in motion and pixel-aligned [▶ 12:29](https://youtu.be/QAbEE9bLfBg?t=749).

**His recommended stack: a modernized "SMAA 4x".**
1. **MSAA for geometric samples.**
   - 4× at 1080p is the sweet spot; 2× at 1440p; 8× at 1080p is overkill [▶ 10:00](https://youtu.be/SxCMaTEoBoI?t=600).
   - 2× MSAA plus a two-position persistent jitter at a stable 60 FPS gives four effective samples (ATI persistence AA / MFAA, made vendor-agnostic) [▶ 10:59](https://youtu.be/SxCMaTEoBoI?t=659).
   - MSAA "belongs in every deferred renderer." If it's expensive, your prepass, G-buffer or stencil is broken [▶ 0:53](https://youtu.be/SxCMaTEoBoI?t=53).
   - Half-Life: Alyx runs 4× MSAA with the whole game at 37% of a 3060 [▶ 18:58](https://youtu.be/jNR5EiqA05c?t=1138).
   - Use hardware SV_Coverage, plus baked vertex flags so flat coplanar edges don't trigger multisampling [▶ 35:14](https://youtu.be/SnNm7rSSvlg?t=2114).
2. **SMAA as the morphological edge pass**, "the only viable morphological option".
   - Use reference-quality SMAA (original Crysis 3) plus Jorge Jimenez's later fixes (about 40% faster).
   - Broken SMAA ports (UE5, CryEngine 5, Nixxes) give it a bad name [▶ 1:20:57](https://youtu.be/SnNm7rSSvlg?t=4857) [▶ video](https://youtu.be/N6sLJhI_Fmg).
3. **A minimal temporal component.**
   - **Two frames only:** blend with the previous frame's SMAA output, never an accumulation buffer. At 60 FPS that can't ghost-trail (Decima 2017, original SMAA T2x) [▶ 1:25:18](https://youtu.be/SnNm7rSSvlg?t=5118) [▶ video](https://youtu.be/lJu_DgCHfx4).
   - **Narrow resolve** (UE's wide filter blurs).
   - **Velocity weighting plus color clamp.**
   - **Motion vectors for everything,** foliage included.
   - **Responsive mask** from VFX and transparents [▶ 1:35:31](https://youtu.be/SnNm7rSSvlg?t=5731) [▶ 1:03:45](https://youtu.be/SnNm7rSSvlg?t=3825).
   - **Jitter texture UVs in sync with the camera jitter**, so jitter acts on geometry only and textures stay sharp. Never use negative mip bias [▶ 17:27](https://youtu.be/jNR5EiqA05c?t=1047) [▶ 12:51](https://youtu.be/QAbEE9bLfBg?t=771).
   - Temporal blending only on detected (MSAA-coverage) edges [▶ 1:20:52](https://youtu.be/SnNm7rSSvlg?t=4852).
   - Ideally, **programmable sample locations** instead of jitter [▶ 1:40:43](https://youtu.be/SnNm7rSSvlg?t=6043).
4. **Specular aliasing is solved at the source.** Use custom mip filtering of normal and roughness maps plus geometric specular-AA shaders (Valve/Vlachos, improved Square Enix version). Never solve it with TAA [▶ 11:17](https://youtu.be/jNR5EiqA05c?t=677) [▶ 0:02](https://youtu.be/SxCMaTEoBoI?t=2).
   - Fresnel-corrected edge normals read by SSR can make edges blend almost like AA [▶ 21:48](https://youtu.be/jNR5EiqA05c?t=1308).

**Budget.** Keep total AA under 1 ms. Two-frame TAA plus SMAA is about 0.36 ms [▶ video](https://youtu.be/lJu_DgCHfx4).

**Cost comparisons** (3060, 1080p):

| Method | Cost |
|---|---|
| UE TAA | about 0.3 ms |
| His "deterministic modified TAA" | about 0.28 ms, almost no ghosting |
| DLAA | about 0.75 ms |
| FSR2 native AA (AW2) | about 2 ms |
| TSR | about 3–3.5 ms, 7–10× TAA |

  Sources: [▶ 12:34](https://youtu.be/KEtb0punTHk?t=754) [▶ video](https://youtu.be/lJu_DgCHfx4) [▶ 5:43](https://youtu.be/0njXa-OknIs?t=343) [▶ 0:56](https://youtu.be/Ls4QS3F8rJU?t=56)

**If you must use FXAA:** use FXAA 3.11 PC, **preset 39** (no dithering), with **subpix off**. UE ships it at 75% subpix [▶ 1:11](https://youtu.be/N6sLJhI_Fmg?t=71).

**AI.**
- The best use is 2× DLDSR-style downsampling (about 99% smoothness), not upscaling from low resolutions [▶ 10:18](https://youtu.be/KEtb0punTHk?t=618).
- DLAA sharpens in motion and stacks into hallucinations: "image clarity, not sharpness" [▶ 11:21](https://youtu.be/KEtb0punTHk?t=681).
- Frame generation cannot fix resolution [▶ video](https://youtu.be/SYUL1tt_olk).

**VRS supersampling (experimental).** 4× SSAA with 2×2 VRS gives 4× MSAA-like geometric density at 1080p shading rate. It is blocked by the base PS5 lacking Tier 2 VRS [▶ 18:14](https://youtu.be/N6sLJhI_Fmg?t=1094).

**No-gos.**
- Infinite-history TAA [▶ 0:43](https://youtu.be/xojL9MdxcRs?t=43).
- Effects designed to need TAA [▶ 6:08](https://youtu.be/lJu_DgCHfx4?t=368).
- Wide resolve filters [▶ video](https://youtu.be/SnNm7rSSvlg).
- Pumped temporal blend variables (KCD2) [▶ 13:00](https://youtu.be/SYUL1tt_olk?t=780).
- Stacked MLAA filters [▶ 1:23:06](https://youtu.be/SnNm7rSSvlg?t=4986).
- Heavy bundled sharpeners [▶ 1:43](https://youtu.be/Ls4QS3F8rJU?t=103).
- TAA without a morphological fallback: jittered edges still stair-step in motion [▶ 11:24](https://youtu.be/SYUL1tt_olk?t=684).
- Proprietary AA as the baseline [▶ video](https://youtu.be/xojL9MdxcRs).
- Ultra Performance upscaling modes [▶ 14:21](https://youtu.be/KEtb0punTHk?t=861).

---

## 14. Temporal dependency & noise patterns

<video src="videos/TemporalGhosting.mp4" controls width="800"></video>

[▶ TemporalGhosting.mp4](videos/TemporalGhosting.mp4)

- His list of effects that commonly break without TAA:
  - **Lighting and shadows:** soft shadows, RT denoising, AO, contact shadows, GI, Lumen.
  - **Surfaces and geometry:** vegetation, hair/fur, dithered geometry, LOD and mesh transitions, camera-clip fades.
  - **Screen effects:** bloom, SSR, translucency, clouds, volumetric fog, virtual textures.

  [▶ 6:29](https://youtu.be/lJu_DgCHfx4?t=389) [▶ 8:54](https://youtu.be/EFXWXRfaSPE?t=534)
- **The fix:** every effect self-resolves, or carries its own temporal accumulation in its own (possibly lower-res) buffer. Never borrow frame-wide TAA. UI, screen-space shadows, SSR, soft shadows and SSGI especially [▶ 6:50](https://youtu.be/2IeYOECebTA?t=410).
- **Noise choice by job:**

| Pattern | Use |
|---|---|
| Ordered/Bayer dither | spatial denoising (AO, sky banding, LOD fades) |
| Blue noise | self-temporally-denoised effects (SSR) |
| White noise | motion blur |
| Interleaved gradient noise (UE default) | never ("looks awful") |

  Sources: [▶ 7:11](https://youtu.be/6Ov9GhEV3eE?t=431) [▶ 12:31](https://youtu.be/ytUD8UkrY18?t=751) [▶ video](https://youtu.be/SnNm7rSSvlg)
- **Dither jitter:** at most **two alternating positions**, so 60 Hz persistence blends them without TAA. Blend between dither "checkpoints", not through the whole pattern [▶ 11:55](https://youtu.be/2IeYOECebTA?t=715).

---

## 15. Transparency, VFX, foliage & hair

- **Half-res effects done right (Fox Engine):**
  - A min/max half-res depth plus two half-res layers, so the upscale is seamless at depth edges.
  - Dead Space Remake and modern CryEngine still show the edge artifacts Fox solved a decade ago [▶ 11:22](https://youtu.be/ljWylilACdI?t=682) [▶ 8:25](https://youtu.be/ElBUUMi_L5c?t=505).
- **Effect geometry:**
  - Small quads, tight cutout geometry, non-overlapping sprite sheets, at most one BC3.
  - Fox renders a big particle scene in about 1 ms.
  - Overwatch 2's FPS-tanking effect breaks all of these [▶ 10:58](https://youtu.be/ljWylilACdI?t=658).
- **Hair:**
  - No TAA-dependent dithered hair [▶ 9:18](https://youtu.be/NxjhtkzuH9M?t=558).
  - Forward or tiled-forward with MSAA [▶ 48:20](https://youtu.be/SnNm7rSSvlg?t=2900).
  - Detroit renders hair well without TAA [▶ 7:57](https://youtu.be/N6sLJhI_Fmg?t=477).
- **Foliage:**
  - Rendered masked in the base pass, never in the prepass or a visibility buffer.
  - Shadows via impostors or a distance atlas.
  - Wind in the vertex shader.

  [▶ 12:06](https://youtu.be/Q0yfz8GO9ic?t=726)

---

## 16. Post-processing

**Tonemapping is a technical foundation, not an artistic choice** [▶ 16:31](https://youtu.be/aB5qxp6SPPQ?t=991).
- **Use the GT/GT7 tonemapper** (Uchimura, open source): linear midsection, contrast toe, smooth shoulder, neutral hue shifts. MGSV and The Callisto Protocol use GT-like curves [▶ 21:36](https://youtu.be/N6sLJhI_Fmg?t=1296) [▶ 1:06:31](https://youtu.be/SnNm7rSSvlg?t=3991).
- **Reject:**
  - ACES 1 (UE5's default): kills detail and color.
  - ACES 2 and AgX: muted.
  - Reinhard: washed out.
  - PBR Neutral: turns orange to pink.

  [▶ video](https://youtu.be/N6sLJhI_Fmg) [▶ video](https://youtu.be/SnNm7rSSvlg)
- **Auto exposure** from a diffuse-only lighting buffer (Fox Engine), plus **auto white balance** with an artist bias. Use a 3D RGBA16 LUT [▶ 1:17:42](https://youtu.be/SnNm7rSSvlg?t=4662) [▶ 1:16:34](https://youtu.be/SnNm7rSSvlg?t=4594).

**Motion blur: pro, if realistic.**
- It is a real phenomenon, but must not smear detail across the whole frame. Limit it by depth or speed [▶ 7:34](https://youtu.be/Te9xUNuR-U0?t=454).
- Replace interleaved gradient noise with a white-noise texture (NFS 2015) and smooth with a **separable pass** (Fox Engine, CryEngine 2008) [▶ 7:02](https://youtu.be/cugr_pRlRt0?t=422) [▶ 12:31](https://youtu.be/ytUD8UkrY18?t=751).
- Trails go **one direction** (behind the object) and are depth-aware. Camera blur only for near depth [▶ 1:50:54](https://youtu.be/SnNm7rSSvlg?t=6654).
- Avoid tiled max-velocity blur (blocky outlines) [▶ 1:45:54](https://youtu.be/SnNm7rSSvlg?t=6354).
- It is not a crutch for 30 FPS [▶ 1:31](https://youtu.be/lJu_DgCHfx4?t=91).

**DOF.**
- Warframe-style cheap, smooth and conservative.
- Avoid Crysis Remastered's haze and UE's dithered DOF.
- Always ship a toggle.

  [▶ 13:13](https://youtu.be/N6sLJhI_Fmg?t=793) [▶ 12:57](https://youtu.be/2IeYOECebTA?t=777)

**Bloom.**
- Kawase blur (MGSV's bloom is "the best looking bloom" he's seen) [▶ video](https://youtu.be/N6sLJhI_Fmg).
- Half-res, composited in the tonemap pass [▶ 12:00](https://youtu.be/SnNm7rSSvlg?t=720).

**Lens effects.**
- Chromatic aberration: a small pinch at the screen edges only, with a toggle [▶ 1:45](https://youtu.be/Te9xUNuR-U0?t=105).
- Use half-res composite buffers, not native-res buffers [▶ 1:04:30](https://youtu.be/SnNm7rSSvlg?t=3870).
- No invisible-but-costly grain (KCD2 spends about 0.1 ms) [▶ 15:52](https://youtu.be/SYUL1tt_olk?t=952).

**Volumetric fog.** Dead Space Remake's 1.3 ms on lowest is unoptimized. IGN-noised CryEngine fog is "one of the most poor-looking" [▶ 9:06](https://youtu.be/ytUD8UkrY18?t=546) [▶ 17:35](https://youtu.be/yxSrDAOB2xc?t=1055).

---

## 17. UI, CPU & workflow

- **UI** is never tied to TAA. Render it to its own target and apply gamma correction while overlaying (Days Gone) [▶ 13:11](https://youtu.be/2IeYOECebTA?t=791) [▶ 1:59:42](https://youtu.be/SnNm7rSSvlg?t=7182).
- No video-based UI copies: Dead Space Remake's hologram menu costs as much as Lumen GI plus reflections [▶ video](https://youtu.be/ytUD8UkrY18).
- **Don't move CPU bloat to the GPU.** GPU-driven designs often exist to cover Blueprint or crowd CPU cost. Prefer fewer, better NPCs [▶ 6:37](https://youtu.be/SnNm7rSSvlg?t=397).
- **"Checkmark culture":** one-click workflows (auto-LOD, enable Nanite, skip bakes) traded for runtime cost [▶ 5:03](https://youtu.be/6Ov9GhEV3eE?t=303).
- **Tools he wants:**
  - A quad-overdraw-aware LOD editor [▶ 3:59](https://youtu.be/UHBBzHSnpwA?t=239).
  - A free AI tool that turns photogrammetry into max-area meshes plus normal maps [▶ video](https://youtu.be/M00DGjAP-mU).
  - Automated texture packing.
  - Engine-side atlas draw ordering [▶ 16:47](https://youtu.be/SYUL1tt_olk?t=1007).

---

## 18. Reference games and what to learn from each

| Game / engine | What he holds up |
|---|---|
| **Days Gone** (custom UE4) | Clean frame, compact G-buffer, resource-split stencil lighting, shadow-map-relit probe GI, micro-detail depth illusion, foliage LODs and impostor shadows, cascade ratios, jittered LOD dither, UI gamma. *Flaw:* blurry TAA |
| **MGSV: The Phantom Pain** (Fox Engine) | Albedo-free lighting G-buffer, material-ID BRDF, stenciled lights, terrain prepass shaded last, half-res min/max VFX, SH GI, GT-like tonemap, Kawase bloom, separable motion blur. *Flaws:* bad FXAA config, poor SSAO |
| **Need for Speed 2015** (Frostbite) | 9.12 ms photorealism, stochastic SSR, Burley diffuse, HBAO, floor-excluded shadow maps, tasteful lens and post effects |
| **Half-Life: Alyx** (Source 2) | 4× MSAA, ≤0.3 ms prepass, filtered mips plus specular AA, baked lighting. *Flaw:* Blinn-Phong/Lambert |
| **Crysis 3** (CryEngine 3) | Reference SMAA 1x/S2x/4x, 2× MSAA cost, stencil lighting and SSS. *Flaws:* broken MSAA stencil, quad clears |
| **The Callisto Protocol** | Advanced BRDF, GT tonemapper, tight light stencils. *Flaws:* floor shadows, shadow copies, BC3 masks |
| **Black Ops III** | Static shadow caching, stable SMAA T2x, tile-classified compute lighting, face-only contact shadows |
| **Detroit: Become Human** | Forward+ with MSAA, gold-standard SSR, hair without TAA, character shadow maps |
| **KCD2** (CryEngine) | Lowest per-draw cost, foliage shadows, fading local shadows, cheap SVOGI. *Flaws:* foliage-only prepass, blurry temporal settings |
| **GT7** | Tonemapper, auto exposure, sky |
| **The Division / Quantum Break / Ghost of Tsushima** | Baked/probe GI with dynamic relighting |

Frequent negative examples:
- Unreal Engine 5 defaults, plus Oblivion Remastered, Silent Hill 2 Remake, Expedition 33 and Borderlands 4.
- Alan Wake 2, Dead Space Remake (its "most unoptimized non-Unreal game"), Jedi Survivor, Warframe's newer renderer.

---

## 19. Cheat sheet

### ✅ Do

**Prepass and geometry**
1. Partial, textureless depth prepass of big close occluders, under 0.3 ms. Shade those objects last.
2. Max-area topology, real LODs, fast synced ordered-dither transitions; instancing and merging for draw calls.

**G-buffer and materials**
3. Compact G-buffer; velocity and emissive written in the base pass; 8-bit shadow masks.
4. 2–3 textures per material: BC1 color, BC4 opacity, two-channel normals, automated packing.

**Lighting**
5. Stencil-volume deferred lighting, split by shading model and resource need.
6. Burley-or-better BRDF plus bent normals, photographically validated.
7. Baked probe/voxel GI relit by shadow maps, ≤2 ms, noiseless.

**Shadows, AO, reflections**
8. Shadow maps with floor exclusion, static caching, density matched to screen (≈1080p+8%, ≤2048²), distance-field far shadows, minimal softening.
9. HBAO-class AO (plus large-scale AO); Frostbite/Detroit-class SSR with a simple traced fallback.

**AA and post**
10. 2–4× MSAA + SMAA + two-frame temporal with UV jitter, velocity weighting and a responsive mask; specular AA via mip filtering and shaders.
11. Every effect owns its temporal stability. Bayer, blue or white noise by job; never IGN.
12. GT7 tonemapper, single-direction depth-aware motion blur, Kawase bloom, toggles for DOF and chromatic aberration.

**Targets and tech choices**
13. Native 1080p60 on PS5-class hardware; vendor-agnostic everything.

### ❌ Don't

**Prepass and geometry**
1. Alpha-tested or textured content in the prepass; full prepasses over 1 ms; D-buffer decals or virtual textures that force one.
2. Nanite on content that could have LODs; micropolygon foliage; bone-skinned foliage.

**Clears and materials**
3. Full-screen quad clears; clearing targets that get overwritten.
4. 8–20+ textures per draw; BC5 normals; BC3 for masks.

**Lighting**
5. Unstenciled or clustered lighting that pays for empty pixels; Lambert as the default.
6. Lumen or other per-frame dynamic GI in static games; lightmaps as the only bake; reflective shadow maps.

**Shadows**
7. Floors in shadow maps; copying shadow maps; VSMs; noisy soft shadows; "Low = no shadows".

**AA and noise**
8. Infinite-history TAA; TSR; FSR2 as AA; any effect that needs TAA; wide resolve; heavy sharpening; IGN.
9. Upscalers or frame gen as "optimization"; proprietary AA as the baseline; 4K brute force.

**Post and targets**
10. ACES/AgX/Reinhard; constant DOF, chromatic aberration, grain and vignette as "cinematic"; tiled-velocity motion blur.
11. 30 FPS targets; still-image or YouTube-compressed quality comparisons.

---

## 20. His own plans

- **The studio and game.** Threat Interactive is a game studio building a realistic, fast third-person action game: about 75% static and 25% dynamic, targeting PS5/Series X at 1080p60. Production was paused until the graphics problems are solved [▶ 0:13](https://youtu.be/lJu_DgCHfx4?t=13) [▶ 1:19](https://youtu.be/6Ov9GhEV3eE?t=79) [▶ 0:09](https://youtu.be/FLxIRkVXGgc?t=9).
- **The engine and funding.** A custom, publicly accessible **Unreal Engine fork** with these ideas, budgeted at about $900k of graphics R&D. Funding comes from Patreon, merch and later investors [▶ 1:31](https://youtu.be/FLxIRkVXGgc?t=91) [▶ 12:16](https://youtu.be/T1MKlxM04L4?t=736).
- **The pipeline chart.** A full pass-by-pass pipeline chart (deferred, 1080p, 3060-class, 60 FPS worst case) is the basis of the 2-hour tutorial [▶ 2:19](https://youtu.be/SnNm7rSSvlg?t=139).
- **Open research items:**
  - DX11 vs DX12/Vulkan shading efficiency
  - PSM for the sun
  - occlusion culling from prepass occluders
  - a vendor-agnostic persistence-MSAA
  - an implicit BRDF beyond Burley
  - a simpler 1080p→4K upscale
  - an overdraw-aware LOD tool

  [▶ video](https://youtu.be/SnNm7rSSvlg) [▶ 11:06](https://youtu.be/SxCMaTEoBoI?t=666) [▶ 7:38](https://youtu.be/qZtNU-4yqtI?t=458)

---

### Video index

All 35 videos are on the Threat Interactive YouTube channel; every quote above links to its timestamp. Video IDs used above:

| ID | Topic |
|---|---|
| SnNm7rSSvlg | 2-hour pipeline tutorial |
| jNR5EiqA05c | Half-Life: Alyx / MSAA |
| yxSrDAOB2xc | Compute RT demo |
| SYUL1tt_olk | KCD2 / CryEngine |
| Q0yfz8GO9ic | Oblivion Remastered / UE 5.6 |
| N6sLJhI_Fmg | Top 10 neglected areas |
| 5lDkHQ1bxG0 | Response video |
| QAbEE9bLfBg | Jedi Survivor |
| KEtb0punTHk | LTT response |
| EFXWXRfaSPE | Blame the tool |
| aB5qxp6SPPQ | Fox Engine |
| lJu_DgCHfx4 | Fake optimization |
| NxjhtkzuH9M | Digital Foundry |
| 0njXa-OknIs | Alan Wake 2 |
| 2IeYOECebTA | Days Gone |
| sjZX5u3I4rM | Textures & GPU utilization |
| Ls4QS3F8rJU | Expedition 33 |
| 07UFu-OX1yI | Silent Hill 2 Remake |
| xojL9MdxcRs | Upscaler blind test |
| 6Ov9GhEV3eE | Dynamic lighting |
| ytUD8UkrY18 | Dead Space Remake |
| SxCMaTEoBoI | Crysis 3 MSAA |
| Xh0NsyJgh2g | Warframe |
| M00DGjAP-mU | Nanite |
| UHBBzHSnpwA | 3× FPS challenge |
| ljWylilACdI | Older effects / Fox VFX |
| Te9xUNuR-U0 | NFS 2015 |
| T1MKlxM04L4 | The Callisto Protocol |
| ElBUUMi_L5c | Crysis 3 rendering |
| qZtNU-4yqtI | BRDFs & realism |
| PhEIa5RtKVA | Raster vs RT |
| FLxIRkVXGgc | FAQ |
| cugr_pRlRt0 | Black Ops III |
| c3zZtVBspzU | Borderlands 4 |
| j13r9PzvgjQ | Days Gone screen-space shadows |
