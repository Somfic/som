# SimonDev: rendering and optimization philosophy

A synthesis of 31 videos from [SimonDev](https://www.youtube.com/@simondev758), written in my own words. Simon is a former games-industry graphics engineer (Radical Entertainment's *Prototype*, an Xbox 360/PS3 title) who later worked at Google on Chrome's tracing and benchmark infrastructure [▶ 2:00](https://youtu.be/easvMCCBFkQ?t=120) [▶ 3:21](https://youtu.be/sx4IIQL0x7c?t=201).

- **Links:** every ▶ link opens the video at the point being discussed, or up to about 30 seconds before it. `[▶ video]` means the moment couldn't be pinned down automatically.
- **Scope:** his AI essay (2dTENijF30c) is used only for engineering-practice points. Six early three.js/JavaScript videos couldn't be downloaded (YouTube rate-limited them): fog, shadows, Minecraft, Chrome dinosaur, Battlefront, JS vs C++.
- **Companion documents:** [Threat Interactive](../RENDERING-PHILOSOPHY.md) · [Acerola](../acerola/PHILOSOPHY.md) · [Tria comparison](../TRIA-COMPARISON.md)

---

## 1. In one paragraph

SimonDev is a **method** person rather than a **verdict** person. Where Threat Interactive tells you which techniques are bad, Simon tells you how to find out what is slow:
- set a budget for the target hardware;
- profile;
- estimate the "speed of light" of the work;
- prefer the simple structure implemented well;
- fix your data layout;
- then do less work, and only then cheat.

He explains *why* optimizations work at the hardware level (2×2 quads, primitive assembly, cache lines), and he is generous towards modern engine tech: he calls Nanite a well-reasoned answer to real hardware limits. On anti-aliasing, TAA, upscaling, tonemapping and noise he says nearly nothing.

---

## 2. Philosophy

### 2.1 Optimization is a process, not a bag of tricks
- **Start from a budget.** First ask what frame rate you are targeting, on what hardware: 30 fps on a low-end phone is a different problem from 120 fps on a PS5. At 60 fps you have 16⅔ ms, shared out between subsystems, and studios give each subsystem its own slice [▶ 1:15](https://youtu.be/phbaxNPJxss?t=75).
- **Profile, fix the biggest thing, profile again.** He has watched experienced developers optimize "blindly" with no plan [▶ 19:40](https://youtu.be/phbaxNPJxss?t=1180).
  - Split CPU from GPU time.
  - Use both top-down analysis (drill down from the frame) and bottom-up analysis (hot functions used everywhere).
  - Tools: VTune, Nsight, Chrome tracing [▶ 2:33](https://youtu.be/phbaxNPJxss?t=153).
- **Prove it's a problem, then build a reproducible benchmark.** His JavaScript walkthrough follows this order [▶ 1:15](https://youtu.be/oewDaISQpw0?t=75):
  1. Confirm the code really is slow.
  2. Isolate it so it can be measured repeatably.
  3. Estimate the theoretical minimum ("speed of light") for the work.
  4. If even that minimum is too slow, go up a level and change the algorithm or the design.
- **A/B test** by copying the slow class and running old against new on identical inputs [▶ 2:36](https://youtu.be/oewDaISQpw0?t=156).
- **Ignore micro-costs while big ones remain.** He calls that "scraping the bottom of the barrel"; readability matters [▶ 4:37](https://youtu.be/oewDaISQpw0?t=277).

### 2.2 A hierarchy: faster → less → cheat
1. **Do the same work faster**: data layout, SIMD, caching.
2. **Do less work.** "Nothing faster than literally just not doing it" [▶ 12:34](https://youtu.be/phbaxNPJxss?t=754).
3. **Cheat and lie** about what the player will notice [▶ 19:22](https://youtu.be/phbaxNPJxss?t=1162).

He counts design cheats as legitimate optimization:
- Silent Hill's fog;
- Mass Effect's elevators that hide loading;
- Jak and Daxter making the player trip when streaming falls behind [▶ 15:04](https://youtu.be/phbaxNPJxss?t=904).

### 2.3 Speed of light and diminishing returns
- Estimate the theoretical maximum for an operation. The closer you get, the more each gain costs, and at some point it stops being worth it.
- Culling doesn't raise that ceiling. It just stops invisible things counting against it [▶ 12:02](https://youtu.be/phbaxNPJxss?t=722).

### 2.4 Design for the worst case
- A camera turn that drops to 1 fps is "awful", even if the average is fine. Minimize the swings [▶ 17:12](https://youtu.be/phbaxNPJxss?t=1032).
- **Prototype's particle budget.** In big explosions every effect drew from one shared particle budget, and density was scaled down, with near and important effects getting more of it. He notes that modern games adjust resolution dynamically instead. The rule: "don't let the worst case be much different than your average case" [▶ 18:14](https://youtu.be/phbaxNPJxss?t=1094).
- **Hitches count.** A 26 ms garbage-collection pause is "basically a skipped frame", which he calls inexcusable [▶ 7:04](https://youtu.be/easvMCCBFkQ?t=424).

### 2.5 Simple, well-implemented beats clever
His signature story is from *Prototype*:
- **The problem.** An adaptive AABB-tree visibility system built by Microsoft's ATG used about 70–80 million of the roughly 90-million-cycle CPU frame budget [▶ 4:16](https://youtu.be/sx4IIQL0x7c?t=256).
- **The first finding.** Forcing everything into the root node, so the tree never split, made it about 10× faster on Xbox 360.
- **The fix.** It was replaced by a "glorified array" with SIMD, plus occluder boxes placed by hand by artists. Visibility then disappeared from the profiler [▶ 5:19](https://youtu.be/sx4IIQL0x7c?t=319).
- **The moral.** "We're in the business of making games, not visibility systems." Complex sparse structures are only worth it if someone can maintain them. The original had no documentation and its author had left [▶ 5:36](https://youtu.be/sx4IIQL0x7c?t=336) [▶ 4:34](https://youtu.be/sx4IIQL0x7c?t=274).

### 2.6 Hardware-aware data
- Memory speed by level: L1, L2, L3, then RAM, which is "roughly forever". A main-memory miss costs at least 100× a cache hit [▶ 5:39](https://youtu.be/247cXLkYt2M?t=339).
- Hardware likes contiguous, predictable memory. "Random access memory can be accessed randomly, but really shouldn't be." He favours data-oriented design and ECS, and doing your "stupid things offline" [▶ 6:02](https://youtu.be/phbaxNPJxss?t=362).
- **Big-O is not game performance.** For small, known inputs (≤1,000 entities, 50,000 particles), constant factors, caching and branch prediction let O(n) beat O(log n). Games aren't "concerned with infinity" [▶ 10:18](https://youtu.be/gCzOhZ_LUps?t=618).
- **Default to dynamic arrays.** Linked lists are a targeted optimization; each node can be a cache miss [▶ 8:11](https://youtu.be/34ky600VTN0?t=491).
- **Allocators.** Experienced game developers write code "with memory allocations in mind": linear, pool, LIFO and per-frame scratch allocators [▶ 12:56](https://youtu.be/easvMCCBFkQ?t=776).

### 2.7 Understand *why* it works
- "Fewer vertices = less work" is the shallow answer for why LODs help. The real reasons are 2×2 quad waste and primitive-assembly limits, and he wants engineers to know that level of detail [▶ 0:27](https://youtu.be/hf27qsQPRLQ?t=27).
- **Learn from dead ends.** Quake's PVS came out of failed attempts [▶ 20:51](https://youtu.be/CMFjgWQCGC8?t=1251).
- **Treat GDC talks as inspiration**, "a Rough Guide rather than a rigid set of steps" [▶ 9:16](https://youtu.be/bp7REZBV4P4?t=556).
- **Art over strict physics when it serves the project.** Bloom is an artistic effect, so "go with whatever works and looks nice" [▶ 1:10](https://youtu.be/ml-5OGZC7vE?t=70). Physically based atmospheres are "difficult to control", and hacks give artists more freedom [▶ 0:50](https://youtu.be/JMUtQcJE2Pw?t=50).

---

## 3. By rendering phase

### 3.1 Frame structure and budgets
- He uses Doom Eternal's frame breakdown to show how each pass gets a budget: GPU skinning, shadow maps, depth prepass, Hi-Z, SSAO, particles, post, UI [▶ 1:43](https://youtu.be/phbaxNPJxss?t=103).
- **Occlusion timing.** Do occlusion work early in the frame, fill the CPU with other work, and read back once. Never stall waiting for query results [▶ 19:11](https://youtu.be/CHYxjpYep_M?t=1151).
- **Spread expensive work over frames.** Terrain chunks were rebuilt one at a time via generators, then old and new were swapped all at once to avoid stutter; chunk objects were pooled [▶ 4:55](https://youtu.be/YO_A5w_fxRQ?t=295).

### 3.2 Prepass and depth
- **Many modern engines use a Z prepass:** colour writes off, a cheap shader [▶ 2:09](https://youtu.be/arn_3WzCJQ8?t=129). He states this as normal practice, without TI's "partial prepass" nuance.
- **Depth precision.** Standard 1/z depth puts about 50% of its values within 1 m and 90% within 10 m [▶ 1:56](https://youtu.be/8bRS9RRWfSs?t=116).
  - **Reversed float depth** is "a common trick" for more precision far away [▶ 4:08](https://youtu.be/arn_3WzCJQ8?t=248).
  - **Logarithmic depth** written from the fragment shader is easy, but it "can hurt some hardware optimizations" (early-Z) [▶ 2:48](https://youtu.be/8bRS9RRWfSs?t=168).
  - Effects that read depth must then undo the log [▶ 5:22](https://youtu.be/8bRS9RRWfSs?t=322).
- **Floating origin for big worlds.** 32-bit floats have about 6–7 significant digits, so at 100 km a 1 mm step disappears and vertices jitter. Build meshes relative to the camera instead. Switching to doubles is "duct tape", since the GPU is 32-bit anyway [▶ 5:39](https://youtu.be/qYdcynW94vM?t=339) [▶ 6:08](https://youtu.be/qYdcynW94vM?t=368).

### 3.3 Geometry, LOD and micro-triangles
This is where he and Threat Interactive overlap most.
- **Micro-triangles fall off a cliff.** A GPU that runs heavy full-screen pixel shaders at 100 fps collapses on a mesh with about one quad per pixel. The drop is sharp between 4×4-pixel and 2×2-pixel triangles [▶ 5:40](https://youtu.be/hf27qsQPRLQ?t=340).
- **2×2 quad shading.** GPUs shade whole 2×2 quads, partly to get mip derivatives. A one-pixel triangle wastes 75% of its work, and every triangle edge wastes more [▶ 12:52](https://youtu.be/hf27qsQPRLQ?t=772).
- **Topology matters.** Following Emil Persson (Humus), max-area triangulation performs best and thin slivers worst [▶ 14:31](https://youtu.be/hf27qsQPRLQ?t=871). That's the same source and conclusion as TI's quad-overdraw argument.
- **Primitive assembly.** RDNA outputs one primitive per clock per primitive unit, and Epic's Nanite talk cites about 4 triangles per clock as the hardware ceiling. That's why Nanite rasterizes tiny triangles in software [▶ 21:40](https://youtu.be/hf27qsQPRLQ?t=1300).
- **Unified shaders** (Xbox 360's Xenos, Nvidia Tesla) mean the bottleneck is the fixed-function stages, not ALU [▶ 4:06](https://youtu.be/hf27qsQPRLQ?t=246).
- **LODs and impostors.** About 50k trees are "trivially cheap" because most are impostors [▶ 2:24](https://youtu.be/hf27qsQPRLQ?t=144). He recommends Ryan Brucks' octahedral impostors, which have normals so they react to light [▶ 16:37](https://youtu.be/phbaxNPJxss?t=997).
- **Vertex data.** Weld vertices, reorder for the vertex cache, pack normals octahedrally and a full tangent frame into 4 bytes, store positions as 16-bit ints with a scale and offset, and quantize UVs [▶ 11:05](https://youtu.be/phbaxNPJxss?t=665).
  - In his tree demo: shared materials gave about 700–800 trees, GPU instancing about 30,000 [▶ 4:55](https://youtu.be/phbaxNPJxss?t=295), and data optimization pushed it past 50,000.
- **Terrain LOD.** A distance-split quadtree gives about 70 chunks for a 32 km view, against about 16,000 for a fixed grid [▶ 4:48](https://youtu.be/YO_A5w_fxRQ?t=288). Put "the resources where they matter" [▶ 4:29](https://youtu.be/YO_A5w_fxRQ?t=269).

### 3.4 Culling: frustum → occlusion → GPU-driven
- **Frustum culling is an "instant win"** [▶ 13:17](https://youtu.be/phbaxNPJxss?t=797). But Cities: Skylines 2 relied on frustum culling alone, which he calls "a really big mistake": it's "the first step, not the only step" [▶ 2:50](https://youtu.be/CHYxjpYep_M?t=170).
- **Artist occluder boxes**, testing the N nearest, as in Just Cause 2's SIMD brute-force box culling. A brute-force SIMD pass can beat a tree. The weakness is that separate occluders can't combine into one [▶ 6:36](https://youtu.be/CHYxjpYep_M?t=396).
- **Hi-Z buffers.** Downsample depth into a mip chain that keeps the farthest value, then test about 4 texels per object. Killzone 3 (on the PS3's SPUs) and Battlefield 3 rasterized occluders in software on the CPU, which naturally combines them [▶ 15:06](https://youtu.be/CHYxjpYep_M?t=906).
- **Hardware occlusion queries** had too much latency. Splinter Cell Conviction moved to GPU-drawn occluders and a single readback [▶ 16:26](https://youtu.be/CHYxjpYep_M?t=986).
- **Modern GPU-driven culling, in two passes** [▶ 20:30](https://youtu.be/CHYxjpYep_M?t=1230):
  1. Draw last frame's visible set.
  2. Build the Hi-Z.
  3. Re-test everything else against it.
  4. Generate the draw arguments in compute.
- **Quake's PVS.** The beam tree and the subdivided raycast both failed. Precomputing visibility between BSP leaves through portals "works incredibly well" [▶ 16:36](https://youtu.be/CMFjgWQCGC8?t=996). Overdraw could otherwise reach 10× [▶ 9:10](https://youtu.be/CMFjgWQCGC8?t=550).

### 3.5 Forward / deferred
- **His one-day WebGL2 engine is a light prepass (deferred lighting) renderer** [▶ 1:22](https://youtu.be/Ms1vvo45Wi8?t=82):
  1. A depth and normals pass.
  2. Per-light screen quads added into a light buffer.
  3. A forward opaque pass that multiplies the light buffer by the albedo.
- **Shortcuts he admits** [▶ 10:13](https://youtu.be/Ms1vvo45Wi8?t=613):
  - World position stored in a float target instead of reconstructed from depth. That's the same choice tria makes.
  - A single light buffer, so specular colour is lost.
- **Light bounding quads** instead of full-screen quads made "no difference" in his tiny demo [▶ 13:51](https://youtu.be/Ms1vvo45Wi8?t=831). That's a scale caveat, not a general verdict.

### 3.6 Lighting and BRDF
- **The rendering equation, simplified:** integrate incoming light × BRDF × N·L over the hemisphere. Lambert is the trivial case [▶ 2:30](https://youtu.be/3so7xdZHKxw?t=150).
- **Practical light roles from games** [▶ 0:51](https://youtu.be/T6PhV4Hz0u4?t=51) [▶ 4:09](https://youtu.be/T6PhV4Hz0u4?t=249):
  - ambient as "poor man's GI";
  - a hemisphere light outdoors;
  - LTC rect-area lights for soft indoor sources;
  - a shadowed directional sun;
  - point lights as all-purpose;
  - spots for flashlights.
- **Grass shading** [▶ 4:50](https://youtu.be/bp7REZBV4P4?t=290):
  - each blade gets a rounded normal;
  - the specular normal fades toward the terrain normal with distance, to avoid aliasing (a geometric specular-AA idea);
  - colour runs from a base gradient to the tip.

### 3.7 Shadows
- **Penumbra size grows with light size and distance from the blocker** [▶ 6:54](https://youtu.be/3so7xdZHKxw?t=414). That's the intuition behind both PCSS and radiance cascades.
- **Decals and shadow maps share the z-fighting fix:** depth bias, or polygon offset [▶ 4:50](https://youtu.be/ZSTgk7JT668?t=290).
- **SDF ray-marched soft shadows** are "soft shadows for almost nothing" [▶ 2:46](https://youtu.be/BNZtUB7yhX4?t=166).

### 3.8 Global illumination
- He calls GI "still very much an unsolved issue". His first graphics project, about 20 years ago, was spherical-harmonics GI [▶ 0:04](https://youtu.be/3so7xdZHKxw?t=4).
- **Radiance Cascades** (Grinding Gear Games, Path of Exile 2) [▶ 12:36](https://youtu.be/3so7xdZHKxw?t=756):
  - Nearby lighting needs fine spatial and coarse angular resolution; distant lighting needs the reverse.
  - Each cascade level doubles the probe spacing and quadruples the directions.
  - Short ray intervals are merged using transmittance.
  - He calls it "simple and extremely fast".
- **Known RC artifacts:** ringing with small lights, and light leaking through thin walls [▶ 14:01](https://youtu.be/3so7xdZHKxw?t=841). "It's graphics, nothing ever works out of the box" [▶ 13:56](https://youtu.be/3so7xdZHKxw?t=836).

### 3.9 Ambient occlusion
- **Ghost of Tsushima-style grass AO is faked from blade density and height.** He calls it "probably the biggest thing" in the look [▶ 5:25](https://youtu.be/bp7REZBV4P4?t=325).

### 3.10 Volumetrics: clouds, atmosphere, fog
- **Beer–Lambert** is both classic fog and the base of volume rendering. Raymarch the volume, then march a second time toward the light at each sample [▶ 1:10](https://youtu.be/Qj_tK_mdRcA?t=70) [▶ 3:21](https://youtu.be/Qj_tK_mdRcA?t=201).
- **Phase function.** Henyey–Greenstein for forward scattering, with Frostbite blending two lobes [▶ 4:18](https://youtu.be/Qj_tK_mdRcA?t=258).
- **Guerrilla's "powdered sugar" effect** via Beer–Powder [▶ 5:13](https://youtu.be/Qj_tK_mdRcA?t=313).
- **Multi-scatter octaves**, as used by Sony Pictures [▶ 6:02](https://youtu.be/Qj_tK_mdRcA?t=362).
- **Shape from Perlin–Worley noise** in a 3D texture [▶ 8:27](https://youtu.be/Qj_tK_mdRcA?t=507).
- **Cost.** Large volumes "tank the frame rate" [▶ 9:56](https://youtu.be/Qj_tK_mdRcA?t=596). His fixes:
  - coarse steps that refine near a hit;
  - SDF skipping;
  - **half resolution or lower** ("it's a cloud").

  He skipped Frostbite's temporal reprojection.
- **Atmosphere.** Physically based Rayleigh/Mie nested loops versus look-up tables [▶ 1:26](https://youtu.be/JMUtQcJE2Pw?t=86), versus an artist-controlled fake made of rim glow, wrap lighting, Fresnel and exponential fog [▶ 5:08](https://youtu.be/JMUtQcJE2Pw?t=308).

### 3.11 Particles and blending
- **Soft particles.** Fade alpha by the gap between scene depth and particle depth. He says he came up with it on his own before Nvidia's 2007 paper, for the pitch demo that got *Prototype* greenlit [▶ 0:16](https://youtu.be/arn_3WzCJQ8?t=16).
  - The falloff must scale with particle size. Prototype's artists preferred a squared falloff [▶ 7:24](https://youtu.be/arn_3WzCJQ8?t=444).
- **One blend mode for additive and alpha.** With `ONE, ONE_MINUS_SRC_ALPHA` and premultiplied colour, each particle chooses additive (alpha → 0) or alpha-blended. Fire and smoke then live in one sorted system, with no popping [▶ 5:22](https://youtu.be/AxopC4yW4uY?t=322).

### 3.12 Anti-aliasing, TAA, upscaling, noise
- **Barely discussed.** He mentions bloom downsampling can shimmer [▶ 2:37](https://youtu.be/ml-5OGZC7vE?t=157), and grass specular normals fading to avoid aliasing.
- **Temporal techniques only show up in culling and clouds.** He calls Assassin's Creed's temporal occlusion reprojection "quite difficult to manage" [▶ 21:05](https://youtu.be/CHYxjpYep_M?t=1265).
- **Noise means procedural noise** (value, gradient, Worley, FBM, domain warping) [▶ 3:42](https://youtu.be/sChQCdbLdHE?t=222) [▶ 5:21](https://youtu.be/sChQCdbLdHE?t=321). There's nothing on sampling noise such as IGN or blue noise.

### 3.13 Post-processing
- **Bloom history** [▶ 5:08](https://youtu.be/ml-5OGZC7vE?t=308) [▶ 7:09](https://youtu.be/ml-5OGZC7vE?t=429) [▶ 7:53](https://youtu.be/ml-5OGZC7vE?t=473) [▶ 13:00](https://youtu.be/ml-5OGZC7vE?t=780):
  1. **Mid-2000s 8-bit thresholded bloom**, which caused the hazy look.
  2. **Kawase**: 4 bilinear taps with growing offsets, the "backbone" of modern bloom.
  3. **Call of Duty 2014** (later used in Unity):
     - no threshold, because the image is HDR;
     - a 13-tap downsample;
     - a Karis average on the first mip;
     - tent-filter upsampling.
  4. **UE4**: Gaussian with a tint per level.
  5. **FFT convolution bloom**: arbitrary shapes, but heavy.
- **Separable blurs:** N² taps become 2N [▶ 4:22](https://youtu.be/ml-5OGZC7vE?t=262).
- **Colour interpolation** in Lab looks better than in RGB or HSV [▶ 1:34](https://youtu.be/eRVRioN4GwA?t=94). **Tonemapping is not discussed.**

### 3.14 Texturing
- **Triplanar mapping** for cliffs [▶ 1:25](https://youtu.be/rNuDkDhadfU?t=85).
- **Splatting from a texture array**, with 4 weights per vertex [▶ 3:46](https://youtu.be/rNuDkDhadfU?t=226).
- **Height-based blending** [▶ 5:41](https://youtu.be/rNuDkDhadfU?t=341).
- **Anti-tiling**, preferring Inigo Quilez's 8-virtual-tile method over Nvidia's texture bombing [▶ 6:14](https://youtu.be/rNuDkDhadfU?t=374).
- **Decals** stretch at grazing angles: "there's no easy solution". Fade them or limit their size [▶ 6:56](https://youtu.be/ZSTgk7JT668?t=416).

---

## 4. Do / don't

| Do | Don't |
|---|---|
| Set a per-platform frame budget before optimizing [▶ 1:15](https://youtu.be/phbaxNPJxss?t=75) | Optimize blindly without a plan [▶ 19:58](https://youtu.be/phbaxNPJxss?t=1198) |
| Profile → fix the biggest → profile again [▶ 19:40](https://youtu.be/phbaxNPJxss?t=1180) | Micro-optimize readable code while hotspots remain [▶ 4:43](https://youtu.be/oewDaISQpw0?t=283) |
| Fix input data: contiguous, quantized, compressed [▶ 5:41](https://youtu.be/phbaxNPJxss?t=341) | Rely on frustum culling alone [▶ 2:48](https://youtu.be/CHYxjpYep_M?t=168) |
| Instance repeated meshes [▶ 4:59](https://youtu.be/phbaxNPJxss?t=299) | Stall waiting on occlusion queries [▶ 17:41](https://youtu.be/CHYxjpYep_M?t=1061) |
| Cull: frustum → spatial → occlusion, conservatively [▶ 2:52](https://youtu.be/CHYxjpYep_M?t=172) | Feed the GPU sub-pixel or sliver triangles [▶ 13:38](https://youtu.be/hf27qsQPRLQ?t=818) |
| LODs and impostors; max-area triangulation [▶ 14:49](https://youtu.be/hf27qsQPRLQ?t=889) | Bloom from 8-bit luminance thresholds [▶ 5:34](https://youtu.be/ml-5OGZC7vE?t=334) |
| Try SIMD brute force before clever trees [▶ 7:07](https://youtu.be/CHYxjpYep_M?t=427) | Let the average hide 1 fps spikes [▶ 17:20](https://youtu.be/phbaxNPJxss?t=1040) |
| Bound the worst case (shared budgets) [▶ 17:14](https://youtu.be/phbaxNPJxss?t=1034) | Adopt complex structures nobody can maintain [▶ 2:48](https://youtu.be/sx4IIQL0x7c?t=168) |
| HDR, threshold-free, Kawase-style bloom [▶ 7:35](https://youtu.be/ml-5OGZC7vE?t=455) | "Fix" precision with doubles [▶ 6:18](https://youtu.be/qYdcynW94vM?t=378) |
| Low-res volumetrics with adaptive steps [▶ 9:56](https://youtu.be/Qj_tK_mdRcA?t=596) | Allow GC or frame hitches [▶ 7:04](https://youtu.be/easvMCCBFkQ?t=424) |

---

## 5. Versus Threat Interactive

| TI position | SimonDev |
|---|---|
| Quad overdraw and topology matter; use LODs | **Strong agreement.** Same Humus source, same max-area conclusion, the same 2×2 explanation, and LODs/impostors as the fix [▶ 12:52](https://youtu.be/hf27qsQPRLQ?t=772) |
| Nanite is a bad default | **Disagrees in tone.** He presents Nanite as the logical answer to micro-triangle and primitive-assembly limits ("they've done their homework", "very cool stuff") [▶ 21:24](https://youtu.be/hf27qsQPRLQ?t=1284) [▶ 23:05](https://youtu.be/CHYxjpYep_M?t=1385). He doesn't argue that it should be the default either. |
| Optimize instead of buying hardware | **Agrees in spirit:** maybe "we're just doing something seriously wrong" [▶ 1:00](https://youtu.be/phbaxNPJxss?t=60). He also expects hardware to make FFT bloom cheap [▶ 13:08](https://youtu.be/ml-5OGZC7vE?t=788). |
| Native resolution, no upscaling | **Partly against.** He is happy with half-res sub-passes and dynamic resolution as load control [▶ 18:35](https://youtu.be/phbaxNPJxss?t=1115). TI also accepts half-res VFX, so this isn't a direct conflict. |
| Anti-TAA, per-effect stability | **Not addressed.** |
| No IGN; GT7 tonemapper; MSAA/SMAA | **Not addressed.** |
| Static shadow caching, culling, light budgets | **Agrees with the method** (budgets, culling, cache what doesn't change) but gives no shadow specifics. |
| Kawase bloom | **Agrees:** Kawase is the "backbone" of modern bloom [▶ 7:09](https://youtu.be/ml-5OGZC7vE?t=429) |

**What he adds for tria:**
- His culling progression (frustum → occluder boxes → Hi-Z → two-pass GPU culling) is the natural roadmap for tria's "no culling at all" (TRIA-COMPARISON §3).
- His "simple structure implemented well" story argues for starting with per-material-mesh frustum culling plus a few hand-placed occluders, not a BVH-driven system.
- Tria's G-buffer stores world position, exactly the shortcut he admits taking in his one-day engine.
