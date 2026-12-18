# Acerola: rendering philosophy

A synthesis of 32 graphics videos from [Acerola](https://www.youtube.com/@Acerola_t), written in my own words. Acerola is a graphics programmer and technical artist. His channel mixes frame-capture breakdowns, re-implementations of game effects, and stylized post-processing.

- **Links:** every ▶ link opens the video at the point being discussed, or up to about 30 seconds before it.
- **Skipped as not about rendering:** the Tetris design analysis, the industry-collapse and "Indie"/"Generative AI" essays, the 2025 recap, the life-sim game, and the file-format video.
- **Companion documents:** [Threat Interactive](../RENDERING-PHILOSOPHY.md) · [SimonDev](../simondev/PHILOSOPHY.md) · [Tria comparison](../TRIA-COMPARISON.md)

---

## 1. In one paragraph

Acerola is the closest YouTuber to Threat Interactive in subject matter and the furthest in temperament.
- **Where they agree:**
  - per-effect millisecond budgets (about 2 ms for a large screen-space effect);
  - benchmarking on a GTX 1660;
  - math over waiting for hardware;
  - Kawase-family blurs;
  - "bake what's static";
  - disgust at SSR;
  - contempt for frame generation and DLSS 5.
- **Where he reverses TI:**
  - **IGN** is "probably the most underrated graphics invention of the past decade".
  - **TAA** is the free denoiser every modern game uses.
  - **Native 4K is "largely a myth"**, which makes DLSS upscaling a reasonable bridge.
  - Fixating on negligible costs is "self-satisfaction".

His other big theme is that **stylization runs through PBR, not around it**.

---

## 2. Philosophy

### 2.1 Budgets, measured on modest hardware
- **What a slow effect means for the frame.** A 5 ms blur is a third of a 60 fps frame and more than half of a 120 Hz one [▶ 1:25](https://youtu.be/YJVYX8tllj4?t=85).
- **Post budgets.** About 2 ms is the ceiling for a big post effect at 1080p [▶ 8:48](https://youtu.be/HMmmBDRy-jE?t=528), and only for something worth it, such as SSAO.
  - A 0.4 ms deband on a 4090 is "really bad"; on low-end cards it could take an eighth of the frame [▶ 27:06](https://youtu.be/au9pce-xg5s?t=1626).
- **He develops mainly on a GTX 1660.** His RTX 4090 arrives as a kitchen joke [▶ 25:35](https://youtu.be/1L-x_DH3Uvg?t=1535).
- **He accepts a cost when the context allows it.** A pixel sorter at 8.5 ms is "good enough" for a photo mode, never for gameplay [▶ 14:37](https://youtu.be/HMmmBDRy-jE?t=877).

### 2.2 Math first, hardware last
- **The first question** is "do we actually have to process billions of pixels?" Waiting 10 years for faster GPUs is the losing answer [▶ 11:32](https://youtu.be/YJVYX8tllj4?t=692).
- **Exact rewrites beat approximations.** A separable kernel isn't a "quirky approximation"; it's mathematically identical and does 95% less work [▶ 17:29](https://youtu.be/YJVYX8tllj4?t=1049).
- **Think like a graphics programmer, not a CPU programmer.** Use textures, samplers and bilinear filtering as free arithmetic [▶ 24:28](https://youtu.be/YJVYX8tllj4?t=1468).

### 2.3 …but optimization isn't a religion
- **He rejects "worship" of optimization.** Graphics cost grows "more exponential" than linear, and 4K arrived just as 1080p became comfortable [▶ 1:16](https://youtu.be/7Nl_a8KruMo?t=76).
- **Native 4K is "largely a myth".** He blames a consumer-hardware "psyop": displays improved much faster than GPUs [▶ 0:52](https://youtu.be/7Nl_a8KruMo?t=52).
- **A game should use close to 100% of its 16 ms.** Idle GPU time is waste [▶ 11:42](https://youtu.be/7Nl_a8KruMo?t=702).
- **Don't obsess over costs that can't matter.** Silksong draws back to front with lots of overdraw, but it's 2D with trivial shaders. Fixating on that is "self-satisfaction" [▶ 4:32](https://youtu.be/au9pce-xg5s?t=272).

### 2.4 Measure; don't armchair
- **His particle experiment.** Most viewers blamed sub-pixel triangles and overdraw. The real bottleneck was the vertex shader's memory fetch. He criticizes Twitter developers who blame "bad topology" [▶ 23:20](https://youtu.be/1L-x_DH3Uvg?t=1400).
- **That doesn't contradict TI's quad-overdraw argument.** His points are one-pixel *points*, and he measured that the GPU "couldn't care less" about their 2×2 quads [▶ 23:37](https://youtu.be/1L-x_DH3Uvg?t=1417).
- **Reverse engineering uses Nsight captures** to get the facts [▶ 4:24](https://youtu.be/ryB8hT5TMSg?t=264).

### 2.5 Realism, hyperrealism, stylization
- **"Math is not real… a cartoon of reality."** You follow the rules for realism or bend them on purpose for style [▶ 1:02](https://youtu.be/KkOkx0FiHDA?t=62).
- **Photoreal and stylized are the same math.** Horizon and God of War are "a few creative decisions and level pulls away" from a Disney look [▶ 34:21](https://youtu.be/KkOkx0FiHDA?t=2061). Stylization goes "through PBR not around" [▶ 1:59](https://youtu.be/ccgl0vh8es8?t=119).
- **Every engine approximates the rendering equation differently.** That's why you can tell a game is "made in Unreal" [▶ 3:20](https://youtu.be/KkOkx0FiHDA?t=200).
- **Hyperrealism isn't realism.** Marketing images and DLSS 5 make things sharper and higher-contrast than reality, and audiences are learning to read that as "real" [▶ 9:29](https://youtu.be/7Nl_a8KruMo?t=569). "Sharpness doesn't make an image more detailed" [▶ 8:44](https://youtu.be/7Nl_a8KruMo?t=524).
- **Art first.** Post-processing is the "spices", not a rescue for a dish "without any sauce" [▶ 10:53](https://youtu.be/au9pce-xg5s?t=653). Do "what looks good instead of what is technically correct" when realism isn't the goal [▶ 14:06](https://youtu.be/9dr-tRQzij4?t=846).

### 2.6 Old tricks stay valid
- **Billboards, parallax mapping and shell texturing are still in modern games**, such as Genshin [▶ 18:49](https://youtu.be/9dr-tRQzij4?t=1129).
- **Tiling is unavoidable.** Aim for "not noticeable" [▶ 1:23](https://youtu.be/yPfagLeUa7k?t=83).
- **Real-time means picking what you can afford.** He compares it to arriving at a five-star restaurant with 14.32 cents: you get the free salad [▶ 18:02](https://youtu.be/yPfagLeUa7k?t=1082).

---

## 3. By rendering phase

### 3.1 Frame structure
- **Typical deferred frame:** G-buffer → shadow maps → lighting (with RT for reflections and GI) → post, all inside 16 ms [▶ 11:18](https://youtu.be/7Nl_a8KruMo?t=678).
- **Engines are "some unethical Frankenstein monster" of forward and deferred** [▶ 7:07](https://youtu.be/Z_-am00EXIc?t=427).
  - **Persona 3 Reload** is forward, plus extra buffers [▶ 12:29](https://youtu.be/dVWkPADNdJ4?t=749).
  - **Lethal Company** is deferred HDRP [▶ 9:01](https://youtu.be/Z_-am00EXIc?t=541).
- **Lethal Company renders at a fixed 860×520** on any display, which is why HDRP is cheap there [▶ 5:28](https://youtu.be/Z_-am00EXIc?t=328).
  - **Volumetrics take about half the frame.** He thinks that's justified because the fog is a gameplay mechanic [▶ 8:29](https://youtu.be/Z_-am00EXIc?t=509).
  - **An indoor scene issues nearly 20,000 events**, mostly for things out of view: "should probably be fixed" [▶ 10:30](https://youtu.be/Z_-am00EXIc?t=630).
- **Persona's pause menu reuses the paused frame:** 376 events instead of about 3,000 more [▶ 19:27](https://youtu.be/dVWkPADNdJ4?t=1167).

### 3.2 Prepass and overdraw
- **Overdraw** wastes about 2 million pixel shades per full-screen layer at 1080p. A Z-prepass avoids it at the price of running the vertex shaders twice [▶ 9:16](https://youtu.be/dVWkPADNdJ4?t=556).
- **Early-Z** skips fragments behind the depth buffer. Unity sorts front to back to help, but it sometimes fails [▶ 23:46](https://youtu.be/9dr-tRQzij4?t=1426).
- **Shell texturing** is overdraw by construction. Discarded pixels don't write depth, so each lower shell still runs, up to 256 fragment shaders per pixel. "Make the most of as few shells as possible" [▶ 24:05](https://youtu.be/9dr-tRQzij4?t=1445).

### 3.3 Geometry, instancing, culling, LOD
- **Instancing:** one draw instead of 20 million. The instance ID indexes a GPU position buffer [▶ 5:12](https://youtu.be/1L-x_DH3Uvg?t=312).
- **Keep data on the GPU.** CPU→GPU copying is "the biggest bottleneck of all graphics programming". Generate instance data in compute [▶ 3:53](https://youtu.be/Y0Ko0kvwfgA?t=233).
- **Billboard grass:** 2.16M triangles at about 500 fps [▶ 2:42](https://youtu.be/Y0Ko0kvwfgA?t=162). At 4.32M vertices per frame, every shader instruction counts [▶ 13:25](https://youtu.be/Y0Ko0kvwfgA?t=805).
- **Geometric 15-vertex blades** cost nearly 90% more than billboards [▶ 6:41](https://youtu.be/jw00MbIJcrk?t=401). GPU frustum culling (vote → prefix-sum → compact) got about 50% back [▶ 7:51](https://youtu.be/jw00MbIJcrk?t=471).
- **Chunks, plus a single-triangle LOD,** took grass from 64 to 82 fps [▶ 3:57](https://youtu.be/PNvlqsXdQic?t=237). Hiding the distance cutoff in fog gave about 100 fps [▶ 4:46](https://youtu.be/PNvlqsXdQic?t=286).
- **VRAM is a cost too:** 7.3M blades take 408 MB, about 8% of a 6 GB card [▶ 6:59](https://youtu.be/PNvlqsXdQic?t=419).
- **Particles:**
  - Moving from instancing to streamed point-cloud vertex buffers took the 1660 from 10M to 30M particles [▶ 25:06](https://youtu.be/1L-x_DH3Uvg?t=1506).
  - Instancing one more IFS generation reached 205M [▶ 29:20](https://youtu.be/1L-x_DH3Uvg?t=1760).
- **Terrain:** LOD is the first real wall, and his demo has "a lot of wasted triangles" [▶ 7:35](https://youtu.be/J1OdPrO7GD0?t=455).
- **Physics** runs on simple proxies, not render meshes [▶ 3:00](https://youtu.be/ja8yCvXzw2c?t=180).

### 3.4 Lighting and BRDF
- **The rendering equation, with the BRDF as "the real meat".** Real time evaluates one or two light directions and ignores the integral [▶ 2:44](https://youtu.be/KkOkx0FiHDA?t=164).
- **Validity checks:** energy conservation and Helmholtz reciprocity [▶ 12:43](https://youtu.be/KkOkx0FiHDA?t=763).
- **Blinn–Phong breaks energy conservation** (1.42 out for 1 in) but is fine on mobile [▶ 19:02](https://youtu.be/KkOkx0FiHDA?t=1142).
- **"Physically based" means derived from microfacets.** It doesn't have to look photoreal [▶ 22:32](https://youtu.be/KkOkx0FiHDA?t=1352).
- **Disney principled BRDF:** Burley diffuse, GGX, Smith G, Schlick Fresnel, artistic sheen and clearcoat [▶ 23:54](https://youtu.be/KkOkx0FiHDA?t=1434) [▶ 27:43](https://youtu.be/KkOkx0FiHDA?t=1663).
  - He shares TI's preference for Burley diffuse, but values "creative control with physical plausibility" over strict correctness [▶ 26:02](https://youtu.be/KkOkx0FiHDA?t=1562).
- **Breaking PBR on purpose, as Persona does:**
  - painted clothing wrinkles;
  - an inverted shadow mask;
  - Fresnel rim lights [▶ 4:58](https://youtu.be/dVWkPADNdJ4?t=298).
- **Half-Lambert for stylized fur** [▶ 14:06](https://youtu.be/9dr-tRQzij4?t=846).
- **Water scatter term (Atlas)** instead of Blinn–Phong "plastic" [▶ 17:09](https://youtu.be/yPfagLeUa7k?t=1029).
- **Analytic normals beat central differences.** For sum-of-sines water and Perlin noise they are exact, and about half the work [▶ 8:04](https://youtu.be/PH9q0HNBjT4?t=484) [▶ 11:51](https://youtu.be/DxUY42r_6Cg?t=711).

### 3.5 Shadows
- **Shadows are often the most expensive part of the pipeline.** RT shadows are accurate but costly; shadow maps cost one pass per light and are limited by memory and bandwidth [▶ 10:07](https://youtu.be/dVWkPADNdJ4?t=607).
- **Foliage "never" casts shadows in games**, because grass would have to be drawn again for every light [▶ 11:31](https://youtu.be/dVWkPADNdJ4?t=691). That echoes TI's exclusion lists for shadow casters.
- **Wasted shadow work:** Persona renders a shadow map for a light behind a closed door [▶ 12:14](https://youtu.be/dVWkPADNdJ4?t=734).
- **Stylized shadows as actual meshes** (Persona's faces, VRChat), because screen-space post is too expensive in VR [▶ 18:06](https://youtu.be/dVWkPADNdJ4?t=1086).
- **Noise for stochastic shadow sampling.** Uniform noise bands, white noise is chaotic, and IGN is "a secret third thing" [▶ 23:10](https://youtu.be/au9pce-xg5s?t=1390).

### 3.6 GI and ray tracing
- **Most "ray tracing" talk really means path tracing.** Whitted-style RT is "far from photo realistic" [▶ 6:21](https://youtu.be/s-9UHZFBH08?t=381). His jam game Philocalia was meant to show that RT alone isn't that impressive; path tracing is [▶ 1:16](https://youtu.be/ccgl0vh8es8?t=76).
- **He restricted geometry to cubes so a compute ray tracer hits 500 fps.** Bounce light is faked with a point light [▶ 2:23](https://youtu.be/s-9UHZFBH08?t=143) [▶ 16:33](https://youtu.be/s-9UHZFBH08?t=993).
- **Persona's RT GI and reflections cost more than the rest of the frame** on a 1660. Turn reflections off below the RTX 20 series [▶ 17:25](https://youtu.be/dVWkPADNdJ4?t=1045).
- **Modern AO, shadows and GI are stochastic rays starting in screen space**, so the choice of noise matters [▶ 22:25](https://youtu.be/au9pce-xg5s?t=1345).

### 3.7 Ambient occlusion
- **SSAO basics.** Without normals (ReShade), rebuild them from depth with a cross product [▶ 22:19](https://youtu.be/jJnwzkBre8Y?t=1339).
- **XeGTAO** is "the most modern publicly available" AO. In his preset it doubled the total cost [▶ 23:28](https://youtu.be/jJnwzkBre8Y?t=1408).
- **Denoising:** "with temporal anti-aliasing you get perfect denoising for free" [▶ 15:38](https://youtu.be/dVWkPADNdJ4?t=938). TI would object strongly.
- **Persona keeps the SSAO dither visible as a stylized pattern.** AO "is actually not realistic in the slightest" [▶ 15:48](https://youtu.be/dVWkPADNdJ4?t=948).
- **Brute-force voxel AO for 100M+ particles.** "Do not try this at home" [▶ 27:51](https://youtu.be/1L-x_DH3Uvg?t=1671).

### 3.8 Reflections
- **SSR is "by far the worst image effect"** in common use, "a complete and total sham" (his example is FF16). It's only used because it's cheap [▶ 18:32](https://youtu.be/PH9q0HNBjT4?t=1112).
- **For water:** a cubemap or skybox lookup with Schlick Fresnel [▶ 19:14](https://youtu.be/PH9q0HNBjT4?t=1154).
- **Persona's RT reflections look bolted on.** The default camera framing already hides the SSR failures [▶ 6:59](https://youtu.be/dVWkPADNdJ4?t=419).

### 3.9 Volumetrics, smoke, water
- **CS2 smoke:**
  - It renders at 480×270 (a quarter of 1080p) inside bounding boxes, then is upscaled and composited [▶ 5:07](https://youtu.be/ryB8hT5TMSg?t=307).
  - Quarter resolution gave a huge frame-rate gain "with surprisingly little difference in appearance" [▶ 27:44](https://youtu.be/ryB8hT5TMSg?t=1664).
  - The smoke pass costs almost as much as all the scene geometry [▶ 4:54](https://youtu.be/ryB8hT5TMSg?t=294). His version takes about 1 ms on a 1660 [▶ 32:38](https://youtu.be/ryB8hT5TMSg?t=1958).
  - **Bake static voxelization** at build time [▶ 13:13](https://youtu.be/ryB8hT5TMSg?t=793).
  - **Rayleigh over Mie, for gameplay readability.** The smoke must look the same from every angle [▶ 26:58](https://youtu.be/ryB8hT5TMSg?t=1618).
  - **Bullet-hole SDFs tank performance.** Only evaluate them in the primary march [▶ 29:45](https://youtu.be/ryB8hT5TMSg?t=1785).
- **FFT ocean:**
  - Four 1024² cascades take 6.6 ms on a 1660; ship four 256² cascades and offer more as a setting [▶ 25:17](https://youtu.be/yPfagLeUa7k?t=1517).
  - Use JONSWAP over Phillips [▶ 8:19](https://youtu.be/yPfagLeUa7k?t=499).
  - Layered cascades hide tiling [▶ 24:12](https://youtu.be/yPfagLeUa7k?t=1452).
- **Fake water:** a sum of exp-sines with fBm and domain warping [▶ 15:07](https://youtu.be/PH9q0HNBjT4?t=907). Displacing vertices on the CPU is "perhaps the worst idea" [▶ 3:59](https://youtu.be/PH9q0HNBjT4?t=239).
- **Buoyancy:**
  - Synchronous GPU readback rules out 60 fps; use async readback and accept the lag [▶ 4:51](https://youtu.be/ja8yCvXzw2c?t=291) [▶ 6:36](https://youtu.be/ja8yCvXzw2c?t=396).
  - Atlas's plane-fit fake allows "hundreds of buoys" [▶ 14:02](https://youtu.be/ja8yCvXzw2c?t=842).

### 3.10 Anti-aliasing, TAA, upscaling
| Topic | His position |
|---|---|
| TAA | The normal fix for flicker, "what all modern games make use of anyways" [▶ 14:38](https://youtu.be/5EuYKEvugLU?t=878). IGN + TAA give "a very accurate approximation" from few samples [▶ 24:31](https://youtu.be/au9pce-xg5s?t=1471). He mocks players who turn it off. |
| Temporal stability | He still disqualifies effects that flicker on small objects (single-sample down/up blur) [▶ 40:48](https://youtu.be/YJVYX8tllj4?t=2448), and he fixes Kuwahara flicker at the source with weighted sectors [▶ 7:52](https://youtu.be/LDhN-JK3U9g?t=472). |
| DLSS upscaling | Barely costs anything and beats bilinear: "a fairly sturdy bridge", though "still blurry" [▶ 3:49](https://youtu.be/7Nl_a8KruMo?t=229). On RTX 40/50 cards native 4K60 is easy, so the bridge should go away [▶ 4:16](https://youtu.be/7Nl_a8KruMo?t=256). |
| Frame generation | "A solution to a problem that doesn't exist", "largely recognized as a failure" [▶ 5:22](https://youtu.be/7Nl_a8KruMo?t=322) |
| DLSS 5 | 26.8 ms; a generative "hyperrealistic Instagram filter". It homogenizes highlights, cools the grading and ignores the artists' intent [▶ 28:54](https://youtu.be/7Nl_a8KruMo?t=1734) [▶ 30:41](https://youtu.be/7Nl_a8KruMo?t=1841) |
| Effect-buffer upscaling | Quarter-res smoke and 1/16-res backgrounds blurred by DOF are fine [▶ 3:48](https://youtu.be/au9pce-xg5s?t=228) |
| FXAA / MSAA / SMAA | FXAA is in his shader suite without comment [▶ 12:39](https://youtu.be/ccgl0vh8es8?t=759). MSAA and SMAA aren't discussed. He admires Manifold Garden's custom edge AA [▶ 16:04](https://youtu.be/LDhN-JK3U9g?t=964). |

### 3.11 Noise and dithering
- **IGN** (Activision, 2014) is "probably the most underrated graphics invention of the past decade". Under constant motion it walks a smooth gradient, and a 1-pixel blur cleans it up [▶ 20:53](https://youtu.be/au9pce-xg5s?t=1253).
- **Silksong's banding** is baked into magnified glow textures [▶ 14:24](https://youtu.be/au9pce-xg5s?t=864).
  - **The fix** is one line of shader code: an IGN dither on the sprite's alpha at draw time, costing nanoseconds [▶ 27:27](https://youtu.be/au9pce-xg5s?t=1647).
  - **A post-process deband is "too late"** [▶ 26:31](https://youtu.be/au9pce-xg5s?t=1591).
- **Dither rules:**
  - Make it pixel-perfect: index by screen position, never by UV, and never bake it into textures [▶ 17:09](https://youtu.be/au9pce-xg5s?t=1029).
  - Bayer is the stylized option, and weak for debanding [▶ 16:07](https://youtu.be/au9pce-xg5s?t=967).
- **Bayer ordered dithering** is precomputed as a lookup table, for pixel-art looks [▶ 5:04](https://youtu.be/8wOUe32Pt-E?t=304). The PS1 used a 4×4 matrix over 15-bit colour [▶ 20:51](https://youtu.be/y84bG19sg6U?t=1251).
- **GPU randomness = hashes (PCG)** [▶ 1:51](https://youtu.be/DxUY42r_6Cg?t=111). Perlin noise needs the quintic interpolant for continuous lighting [▶ 13:03](https://youtu.be/DxUY42r_6Cg?t=783).

### 3.12 Post-processing
**Blur, the "20,000 FPS" video:**

| Method | Cost | Notes |
|---|---|---|
| Naive 2D box/Gaussian | 5 ms on a 4090, 28 ms on a 1660 | [▶ 4:29](https://youtu.be/YJVYX8tllj4?t=269) |
| Separable | 0.2 ms / 2 ms | Exact [▶ 17:41](https://youtu.be/YJVYX8tllj4?t=1061) |
| Kawase | 0.12 ms | Bilinear taps [▶ 21:18](https://youtu.be/YJVYX8tllj4?t=1278) |
| Single-sample down/up | 45 µs | Flickers; "completely disqualifies" it [▶ 41:15](https://youtu.be/YJVYX8tllj4?t=2475) |
| Dual filter (Bjørge, "dual Kawase") | 49 µs | ≈σ12, −99.8% pixels [▶ 36:31](https://youtu.be/YJVYX8tllj4?t=2191) |

The separable Gaussian is still "the best all around" when artists need a strength slider [▶ 39:44](https://youtu.be/YJVYX8tllj4?t=2384). Bokeh can't be separated, so games undersample and denoise [▶ 43:00](https://youtu.be/YJVYX8tllj4?t=2580).

**Bloom:**
- "99% of the time" it improves a game, if kept tasteful [▶ 12:25](https://youtu.be/au9pce-xg5s?t=745).
- In FF14 his added bloom haloed hair, so he switched to a colour-dodge blend [▶ 15:23](https://youtu.be/jJnwzkBre8Y?t=923).

**HDR and exposure:**
- **An 8-bit back buffer makes later tonemapping pointless.** He injected his own HDR buffer [▶ 7:19](https://youtu.be/jJnwzkBre8Y?t=439).
- **Auto exposure** uses a 256-bin luminance histogram in compute, not a 1×1 average [▶ 13:29](https://youtu.be/jJnwzkBre8Y?t=809).

**Tonemapping:**
- **Minecraft, early:** ACES filmic looked "most appealing" [▶ 19:59](https://youtu.be/dSS5HuSr4SQ?t=1199).
- **FF14:** Narkowicz ACES gave "mega bloom" oversaturation, so he replaced it with a Hable-based filmic curve [▶ 18:58](https://youtu.be/jJnwzkBre8Y?t=1138).
- **DOF:** an invertible c/(1+luma) curve, which lets highlights be reconstructed [▶ 8:26](https://youtu.be/v9x_50czf-4?t=506).
- He never mentions GT7 or AgX.

**Depth of field:**
- Split near and far fields by circle of confusion [▶ 1:54](https://youtu.be/v9x_50czf-4?t=114).
- A 49-tap bokeh [▶ 5:58](https://youtu.be/v9x_50czf-4?t=358).
- The Karis average suppresses fireflies; inverting it brings highlights back for bokeh [▶ 12:09](https://youtu.be/v9x_50czf-4?t=729).
- HDRP's DOF is "absurdly expensive" for a helmet visor [▶ 13:25](https://youtu.be/Z_-am00EXIc?t=805).

**Sharpening:**
- Use AMD CAS (Lottes) rather than a naive kernel [▶ 15:47](https://youtu.be/jJnwzkBre8Y?t=947).
- Unity's single-pass Uber Post is "the right thing" [▶ 14:09](https://youtu.be/Z_-am00EXIc?t=849).

**Colour:**
- Generate palettes in Oklab, not HSL [▶ 30:36](https://youtu.be/fv-wlo8yVhk?t=1836).
- sRGB covers about 35% of the visible range [▶ 23:43](https://youtu.be/fv-wlo8yVhk?t=1423).
- Post order matters, for example exposure versus gamma [▶ 9:29](https://youtu.be/ccgl0vh8es8?t=569).

### 3.13 Stylization (his specialty)
- **Difference of Gaussians → XDoG → flow-based DoG** for line art, crosshatching and watercolour [▶ 4:03](https://youtu.be/5EuYKEvugLU?t=243) [▶ 5:10](https://youtu.be/5EuYKEvugLU?t=310).
- **Kuwahara → generalized → anisotropic** for a painterly look [▶ 13:05](https://youtu.be/LDhN-JK3U9g?t=785).
  - Polynomial weights replace Gaussians at the same look [▶ 10:34](https://youtu.be/LDhN-JK3U9g?t=634).
  - Before that fix, a 13 ms version was "borderline illegal" [▶ 9:59](https://youtu.be/LDhN-JK3U9g?t=599).
- **Lethal Company:** posterize the *volumetric lighting*, plus depth and colour edge detection [▶ 9:52](https://youtu.be/Z_-am00EXIc?t=592).
- **PS1 look:** affine texturing plus clip-space vertex snapping, "only a couple lines of shader code" [▶ 24:11](https://youtu.be/y84bG19sg6U?t=1451).
- **Posterizing light** is the base of most toon shaders [▶ 0:48](https://youtu.be/fv-wlo8yVhk?t=48).

### 3.14 GPU and compute practice
- **His four bottlenecks:** memory budget, ALU, bandwidth, and uneven work distribution [▶ 10:48](https://youtu.be/HMmmBDRy-jE?t=648).
- **Bandwidth.** Sampling a precomputed 8-bit key instead of the 64-bit colour gave −87.5% bandwidth and +50% speed [▶ 11:20](https://youtu.be/HMmmBDRy-jE?t=680).
- **Groupshared memory** cut time by about 90% [▶ 13:01](https://youtu.be/HMmmBDRy-jE?t=781).
- **A dispatch ends when its slowest group does,** so cap the uneven work [▶ 14:19](https://youtu.be/HMmmBDRy-jE?t=859).
- **Parallel reduction** across several dispatches [▶ 12:08](https://youtu.be/_4DtmRcTbhk?t=728). Sequential work on the GPU is a red flag [▶ 7:54](https://youtu.be/1L-x_DH3Uvg?t=474).
- **Synchronous readback** can cost 40 ms or more [▶ 6:00](https://youtu.be/HMmmBDRy-jE?t=360).
- **Cache uniforms; compile each shader once** [▶ 14:01](https://youtu.be/5y1Oin7CcI4?t=841) [▶ 10:11](https://youtu.be/5y1Oin7CcI4?t=611).
- **Bake anything static at build time** [▶ 12:12](https://youtu.be/ryB8hT5TMSg?t=732).

---

## 4. Do / don't

| Do | Don't |
|---|---|
| Keep big post effects to about 2 ms at 1080p [▶ 8:48](https://youtu.be/HMmmBDRy-jE?t=528) | Use SSR ("complete and total sham") [▶ 18:40](https://youtu.be/PH9q0HNBjT4?t=1120) |
| Use separable or dual-filter blurs [▶ 37:49](https://youtu.be/YJVYX8tllj4?t=2269) | Ship flickery single-sample blurs [▶ 41:15](https://youtu.be/YJVYX8tllj4?t=2475) |
| Keep instance data on the GPU; cull with compute [▶ 4:17](https://youtu.be/PNvlqsXdQic?t=257) | Issue one draw per blade, or stream positions from the CPU [▶ 4:28](https://youtu.be/1L-x_DH3Uvg?t=268) |
| Profile before blaming topology [▶ 23:32](https://youtu.be/1L-x_DH3Uvg?t=1412) | Use frame generation or DLSS 5 [▶ 31:01](https://youtu.be/7Nl_a8KruMo?t=1861) |
| Render volumetrics at quarter resolution [▶ 27:46](https://youtu.be/ryB8hT5TMSg?t=1666) | Deband in post after the damage [▶ 20:47](https://youtu.be/au9pce-xg5s?t=1247) |
| Dither at draw time with screen-space IGN [▶ 24:51](https://youtu.be/au9pce-xg5s?t=1491) | Bake dithers into textures [▶ 20:47](https://youtu.be/au9pce-xg5s?t=1247) |
| Use a histogram for auto exposure; HDR buffer, then tonemap [▶ 9:20](https://youtu.be/jJnwzkBre8Y?t=560) | Do synchronous GPU→CPU readback [▶ 6:23](https://youtu.be/ja8yCvXzw2c?t=383) |
| Bake static data [▶ 12:40](https://youtu.be/ryB8hT5TMSg?t=760) | Run sequential algorithms on the GPU [▶ 11:34](https://youtu.be/_4DtmRcTbhk?t=694) |
| Use analytic normals and derivatives [▶ 12:03](https://youtu.be/DxUY42r_6Cg?t=723) | Use linear interpolation for animation [▶ 10:41](https://youtu.be/ryB8hT5TMSg?t=641) |
| Use Oklab for palettes [▶ 35:25](https://youtu.be/fv-wlo8yVhk?t=2125) | Apply Kuwahara to already-stylized art [▶ 14:36](https://youtu.be/LDhN-JK3U9g?t=876) |

---

## 5. Versus Threat Interactive

| TI position | Acerola |
|---|---|
| Anti-TAA; per-effect stability | **Disagrees.** TAA is the standard denoiser and IGN's partner [▶ 15:42](https://youtu.be/dVWkPADNdJ4?t=942). He still rejects flicker at the source in his own effects [▶ 41:12](https://youtu.be/YJVYX8tllj4?t=2472). |
| IGN: never | **Strongly disagrees.** "Most underrated graphics invention" [▶ 21:07](https://youtu.be/au9pce-xg5s?t=1267) |
| Native resolution; no upscalers | **Mixed.** Native 4K is "largely a myth" and DLSS is a fair bridge [▶ 0:54](https://youtu.be/7Nl_a8KruMo?t=54), but it's "still blurry" and he wants it to go away [▶ 3:15](https://youtu.be/7Nl_a8KruMo?t=195) |
| Frame gen and AI reconstruction are bad | **Strongly agrees.** Frame gen is a failure; DLSS 5 is an Instagram filter costing 26.8 ms [▶ 28:54](https://youtu.be/7Nl_a8KruMo?t=1734) |
| Optimize, don't buy hardware | **Agrees on method, rejects the slogan.** Math over hardware, 1660 benchmarks and 2 ms budgets [▶ 11:47](https://youtu.be/YJVYX8tllj4?t=707). But optimization isn't a religion [▶ 1:16](https://youtu.be/7Nl_a8KruMo?t=76). |
| SSR is bad | **Agrees, more harshly** [▶ 18:40](https://youtu.be/PH9q0HNBjT4?t=1120) |
| Burley diffuse | **Agrees.** He teaches the Disney/Burley BRDF [▶ 23:54](https://youtu.be/KkOkx0FiHDA?t=1434) |
| Kawase bloom/blur | **Agrees.** Dual filter at 49 µs; Kawase is a "generational innovation" [▶ 28:28](https://youtu.be/YJVYX8tllj4?t=1708) |
| Exclude foliage from shadows | **Agrees** (games "never" shadow foliage) [▶ 11:31](https://youtu.be/dVWkPADNdJ4?t=691) |
| GT7 over ACES/AgX | **Not addressed.** He dropped ACES for a Hable curve on practical grounds [▶ 18:58](https://youtu.be/jJnwzkBre8Y?t=1138) |
| Nanite/Lumen | **Not addressed.** He steers beginners away from Unreal and calls HDRP "not meant" for performance [▶ 4:46](https://youtu.be/Z_-am00EXIc?t=286) |
| MSAA/SMAA | **Not addressed.** |

**What he adds for tria:**
- **Dither at draw time.** His Silksong fix argues for dithering the output and any banding-prone gradients (sky, fog, glows) when they are drawn, not in post. Tria already dithers the output ±1/255 with IGN; he'd keep IGN there, TI wouldn't.
- **Quarter-res volumetrics.** His CS2 smoke supports running tria's froxel and lamp-halo work at reduced resolution.
- **Bandwidth.** His 8-bit precomputed-key result (−87.5% bandwidth, +50% speed) is the same argument as TRIA-COMPARISON §4–5 for shrinking the RGBA32F G-buffer and images.
- **Histogram auto exposure.** Tria uses a geometric mean; he'd move to a histogram for stability.
