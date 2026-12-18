# Fabien Sanglard — How Classic Engines Rendered, and What It Teaches

A synthesis of the rendering-related writing on [fabiensanglard.net](https://fabiensanglard.net/): his source-code reviews of id Software, 3D Realms and other engines, his hardware histories (Rendition, 3dfx), his "Building a Quake PC" benchmark series, and his own small engine and shader write-ups. Everything below is paraphrased in my own words. Every factual point links to the article it comes from. Where I draw a conclusion the articles don't state, it is marked ***(inference)***.

**What the source is.** Sanglard is a software engineer who reads old game source code and hardware documentation and explains it with diagrams. He is a *historian and explainer*, not a polemicist: he rarely tells the reader what to do. Most "lessons" here are therefore lessons the engines demonstrate, plus the occasional opinion from Sanglard or from developers he quotes (Carmack, Abrash, Silverman, Blackley, Rendition's Walt Donovan).

**Companion doc.** This file mirrors the headings of [RENDERING-PHILOSOPHY.md](../RENDERING-PHILOSOPHY.md) (Threat Interactive) where they apply, and section 5 compares the two directly.

---

## 1. Articles covered

| # | Article | Engine / subject | Era of subject | Link |
|---|---|---|---|---|
| 1 | Wolfenstein 3D for iPhone code review | Wolf3D raycaster, iPhone GL port | 1992 / 2009 | [wolf3d](https://fabiensanglard.net/wolf3d/index.php) |
| 2 | FizzleFade | Wolf3D death transition (LFSR) | 1992 | [fizzlefade](https://fabiensanglard.net/fizzlefade/index.php) |
| 3 | Game Engine Black Book (announcement) + update | Book series on Wolf3D / Doom | 1992–93 | [GEBB](https://fabiensanglard.net/Game_Engine_Black_Book/index.php), [gebb update](https://fabiensanglard.net/gebb/index.html), [Doom book](https://fabiensanglard.net/gebbdoom/index.html) |
| 4 | Doom source code review (classic renderer) | id Tech 1 | 1993 | [doomClassicRenderer](https://fabiensanglard.net/doomIphone/doomClassicRenderer.php) |
| 5 | Doom iPhone code review | id Tech 1 → OpenGL ES | 1993 / 2009 | [doomIphone](https://fabiensanglard.net/doomIphone/index.php) |
| 6 | The Polygons of Doom: PSX | PlayStation Doom | 1995 | [doom_psx](https://fabiensanglard.net/doom_psx/index.html) |
| 7 | Why fastDOOM is fast | Modern DOS Doom fork | 1993 / 2025 | [fastdoom](https://fabiensanglard.net/fastdoom/index.html) |
| 8 | IBM PS/1 2168: Doom | Doom on a 486 | 1993 | [2168/doom](https://fabiensanglard.net/2168/doom/index.html) |
| 9 | Quake code review (architecture, rendition) | Quake / QuakeWorld GL | 1996 | [quakeSource](https://fabiensanglard.net/quakeSource/index.php), [rendition](https://fabiensanglard.net/quakeSource/quakeSourceRendition.php) |
| 10 | Quake ASM optimizations in-depth | Quake software renderer | 1996 | [quake_asm_optimizations](https://fabiensanglard.net/quake_asm_optimizations/index.html) |
| 11 | Building a Quake PC: Quake / VQuake / GLQuake | Period hardware benchmarks | 1996–97 | [quake](https://fabiensanglard.net/quake_pc/quake/index.html), [vquake](https://fabiensanglard.net/quake_pc/vquake/index.html), [glquake](https://fabiensanglard.net/quake_pc/glquake/index.html) |
| 12 | Why WinQuake exists | DOS vs Win32 video paths | 1997 | [winquake](https://fabiensanglard.net/winquake/index.html) |
| 13 | The story of the Rendition V1000 | First programmable PC 3D chip | 1996 | [vquake (history)](https://fabiensanglard.net/vquake/index.html) |
| 14 | The story of the 3dfx Voodoo 1 | Fixed-function 3D accelerator | 1996 | [3dfx_sst1](https://fabiensanglard.net/3dfx_sst1/index.html) |
| 15 | Quake 2 code review (intro, software, OpenGL) | id Tech 2 | 1997 | [intro](https://fabiensanglard.net/quake2/index.php), [software](https://fabiensanglard.net/quake2/quake2_software_renderer.php), [OpenGL](https://fabiensanglard.net/quake2/quake2_opengl_renderer.php) |
| 16 | Quake 3 code review (intro, renderer) | id Tech 3 | 1999 | [intro](https://fabiensanglard.net/quake3/index.php), [renderer](https://fabiensanglard.net/quake3/renderer.php) |
| 17 | Duke Nukem 3D code review (overview, Build internals) | Build engine | 1996 | [duke3d](https://fabiensanglard.net/duke3d/index.php), [internals](https://fabiensanglard.net/duke3d/build_engine_internals.php) |
| 18 | Trespasser CG source code review | Trespasser engine | 1998 | [trespasser](https://fabiensanglard.net/trespasser/index.php) |
| 19 | Another World code review + "Another World Polygons" series | Out of This World VM | 1991 | [code review](https://fabiensanglard.net/anotherWorld_code_review/index.php), [polygons intro](https://fabiensanglard.net/another_world_polygons/index.html), [PC DOS](https://fabiensanglard.net/another_world_polygons_PC_DOS/index.html), [Amiga](https://fabiensanglard.net/another_world_polygons_amiga500/index.html) |
| 20 | Commander Keen: Adaptive Tile Refresh | EGA side-scroller | 1990 | [ega](https://fabiensanglard.net/ega/index.html) |
| 21 | Doom 3 code review (overview, dmap, renderer, profiling, interviews) | id Tech 4 | 2004 | [overview](https://fabiensanglard.net/doom3/index.php), [dmap](https://fabiensanglard.net/doom3/dmap.php), [renderer](https://fabiensanglard.net/doom3/renderer.php), [profiling](https://fabiensanglard.net/doom3/profiling.php), [interviews](https://fabiensanglard.net/doom3/interviews.php) |
| 22 | Doom 3 BFG code review + documentation list | id Tech 4 (2012 rework) | 2012 | [intro](https://fabiensanglard.net/doom3_bfg/index.php), [threading](https://fabiensanglard.net/doom3_bfg/threading.php), [renderer](https://fabiensanglard.net/doom3_bfg/renderer.php), [docs](https://fabiensanglard.net/doom3_documentation/index.php) |
| 23 | iPhone 3D engine (dEngine) | His own mobile engine | 2009 | [dEngine](https://fabiensanglard.net/dEngine/index.php) |
| 24 | Fillrate issues | iPhone 4 / iPad, Infinity Blade | 2010 | [fillrate_issues](https://fabiensanglard.net/fillrate_issues/) |
| 25 | Shadow mapping, VSM, bump mapping tutorials | His own GL experiments | 2008–09 | [shadowmapping](https://fabiensanglard.net/shadowmapping/index.php), [VSM](https://fabiensanglard.net/shadowmappingVSM/index.php), [bumpMapping](https://fabiensanglard.net/bumpMapping/index.php) |
| 26 | Timer and framerate | Fixed vs variable timestep | general | [timer_and_framerate](https://fabiensanglard.net/timer_and_framerate/index.php) |

**Caveats.**
- **Reading method.** Pages were read through an automated fetch-and-summarize tool, so I worked from structured summaries of each page, not from a line-by-line reading. Numbers were cross-checked where two articles overlap (e.g., Quake fps figures), but treat small details as "as reported."
- **Gaps on the site.** Several things you'd expect are *not* on these pages: the Wolfenstein 3D raycaster internals (compiled scalers, VGA Mode Y details) and Doom's lighting/colormap system live in the *Game Engine Black Books*, which the site only announces ([GEBB](https://fabiensanglard.net/Game_Engine_Black_Book/index.php), [gebb update](https://fabiensanglard.net/gebb/index.html) — the PDFs are free there). I did not read the books. Likewise the Quake 3 renderer page does not cover curved surfaces, shader sorting or the fast inverse square root, and the Duke 3D page does not cover shade tables or voxels. I have not filled these gaps from memory.
- **Era.** Most of this is 1990–2004 technology. Lessons are transferable in spirit (cost models, visibility, caching), not in specifics.
- **Not covered:** SNES/CPS-1/Street Fighter II sprite-hardware posts, Second Reality, the ray-tracer "business card" posts and the CUDA SM history. They are about 2D hardware or offline rendering and add little to a game-renderer pipeline discussion.

---

## 2. Recurring themes

### 2.1 The hardware defines the algorithm
Sanglard's central framing — the reason he wrote the Black Books — is that these engines only make sense once you know the machine. He cites the early-90s PC's segmented memory, lack of an FPU and slow VGA as the obstacles id had to work around ([GEBB](https://fabiensanglard.net/Game_Engine_Black_Book/index.php)). Concrete examples across the site:
- **No FPU → fixed point.** Doom uses 16.16 fixed point and 32-bit binary angles because most 1993 PCs had no floating-point unit ([Doom renderer](https://fabiensanglard.net/doomIphone/doomClassicRenderer.php)). Build avoids floats too, except in sloped-surface code — and that exception made 486SX machines crawl, because the x87 instructions fell back to software emulation ([Build internals](https://fabiensanglard.net/duke3d/build_engine_internals.php)).
- **Pentium FPU → Quake.** Quake leans on floating point and on the Pentium's free `fxch`, which lets the x87 stack behave like a register file. Cyrix and AMD K5 chips, with unpipelined FPUs, ran it at roughly half the speed of an Intel chip ([Quake PC](https://fabiensanglard.net/quake_pc/quake/index.html), [ASM](https://fabiensanglard.net/quake_asm_optimizations/index.html)).
- **The bus is the wall.** Redrawing a full EGA screen every frame over ISA would have capped Commander Keen at about 5 fps, which is why it redraws only changed tiles ([Keen](https://fabiensanglard.net/ega/index.html)). A naive full-screen clear on a 1991 PC ran under 5 fps; reordering it to avoid bank switches doubled that ([AW PC](https://fabiensanglard.net/another_world_polygons_PC_DOS/index.html)). fastDOOM's analysis puts video writes over the bus and VGA port I/O ahead of arithmetic as the 486 bottleneck ([fastDOOM](https://fabiensanglard.net/fastdoom/index.html)).
- **The palette as a compute unit.** Palette swaps set the mood in Another World for free, and an "add 8 to the index" trick gives translucency ([AW polygons](https://fabiensanglard.net/another_world_polygons/index.html)); Quake 2's software renderer does lighting *and* translucency as table lookups in its colormap ([Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php)).
- **The GPU's quirks.** PSX Doom draws walls as 1-pixel-wide columns because the PlayStation's affine texturing distorts large polygons ([PSX Doom](https://fabiensanglard.net/doom_psx/index.html)). Doom 3's additive light passes rely on GPU color saturating instead of wrapping ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php)).

### 2.2 Do as little work as possible — and never do it twice
- **Draw each pixel once.** Doom's walls, Build's walls and Quake's world are all designed to write each screen pixel once; Quake 2's software renderer reaches essentially zero world overdraw ([Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php)). Sanglard rates Trespasser's renderer below Quake 2's precisely because it didn't achieve that ([Trespasser](https://fabiensanglard.net/trespasser/index.php)).
- **Cache what doesn't change.** Quake's surface cache (lit textures reused across frames), Another World's background buffers, Keen's dirty tiles, Trespasser's impostors, fastDOOM's "don't redraw an unchanged status bar" (worth about 2 fps) ([fastDOOM](https://fabiensanglard.net/fastdoom/index.html)).
- **Precompute what can be precomputed.** BSP trees, PVS, radiosity lightmaps, Doom 3's static shadow volumes ([dmap](https://fabiensanglard.net/doom3/dmap.php)), Quake 2's gamma table ([Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php)).

### 2.3 The optimizer's mindset (Carmack, Abrash, Silverman)
- **Measure, then hand-tune only the hot loop.** In Quake, about 32 assembly functions do the real work, and one span rasterizer accounts for most of the gain: the C-only build runs at roughly half speed (22.7 vs 42.2 fps) and `D_DrawSpans8` alone is worth 12.6 of the ~19.5 fps difference ([ASM](https://fabiensanglard.net/quake_asm_optimizations/index.html)).
- **Exploit the chip's parallelism.** Abrash starts the expensive perspective divide for the next 8-pixel run while the integer pipes draw the current one, hiding a divide that can take ~39 cycles ([ASM](https://fabiensanglard.net/quake_asm_optimizations/index.html)).
- **Simplicity in data.** Build is two flat arrays (sectors, walls) with portal links ([Build](https://fabiensanglard.net/duke3d/build_engine_internals.php)); Doom's visplanes are a flat array with a linear search ([Doom](https://fabiensanglard.net/doomIphone/doomClassicRenderer.php)).
- **Know when assembly era is over.** By Doom 3, Sanglard notes, the gains come from shaders, VBOs, SIMD and multi-core rather than hand-written assembly ([Doom 3](https://fabiensanglard.net/doom3/index.php)). The Quake 2 OpenGL renderer is half the code of the software one, has no assembly, and is ~30% faster with better visuals ([Q2 GL](https://fabiensanglard.net/quake2/quake2_opengl_renderer.php)).
- **Restrict scope.** Trespasser's lead programmer reflected that he should have done less ([Trespasser](https://fabiensanglard.net/trespasser/index.php)). Carmack's Doom 3 regrets are about overused scripting and text formats, not about the renderer ([interviews](https://fabiensanglard.net/doom3/interviews.php)).

### 2.4 Every hardware transition changes what "optimal" means
The site traces one long arc: software span renderers that obsess over zero overdraw → early 3D cards where a hardware Z-buffer makes overdraw cheap → programmable GPUs where per-pixel shading cost makes overdraw expensive again (Doom 3's depth prepass). See §3.9–3.12.

---

## 3. By engine (chronological)

### 3.1 Commander Keen (1990) — adaptive tile refresh
- **Constraint:** EGA mode 0Dh (320×200, 16 colors, four bitplanes); a full frame is 32,000 bytes, too much to push every frame over ISA ([Keen](https://fabiensanglard.net/ega/index.html)).
- **Scroll in hardware.** Vertical scroll by moving the CRTC start address; horizontal by coarse 8-pixel start-address steps plus the pel-panning register for 0–7 pixels ([Keen](https://fabiensanglard.net/ega/index.html)).
- **Redraw only differences.** When the virtual screen has to re-center ("jolt"), the engine compares tile IDs and rewrites only mismatches; designers used repeating tiles so a jolt touched few tiles (the example: 40 of 250). Sprites are handled with a dirty-tile list restored each frame ([Keen](https://fabiensanglard.net/ega/index.html)).
- Keen 4–6 replaced the jolt by letting the start address drift and wrap at 64 KiB, so only the new leading strip is drawn ([Keen](https://fabiensanglard.net/ega/index.html)).
- **Lesson:** content authoring (repeating tiles) was shaped to suit the renderer's cost model.

### 3.2 Another World (1991) — polygons, a VM and background caching
- **Representation:** everything is flat-colored polygons, drawn by a bytecode VM's "draw" system call; 320×200, 16 colors to match the Atari ST ([AW code review](https://fabiensanglard.net/anotherWorld_code_review/index.php), [AW polygons](https://fabiensanglard.net/another_world_polygons/index.html)).
- **Overdraw is accepted, then cached away.** Composition is a painter's algorithm with heavy overdraw (the first background is 981 polygons), but static backgrounds are drawn once into a background buffer and copied each frame. Objects that stop moving (a parked car) get baked into the background. A second background buffer keeps the previous scene for cheap switching in cinematics ([AW polygons](https://fabiensanglard.net/another_world_polygons/index.html)).
- **Translucency as a palette trick:** in 8-color scenes, a special color index means "read the framebuffer pixel and add 8" — the light beams use it ([AW polygons](https://fabiensanglard.net/another_world_polygons/index.html)).
- **Per-platform rasterization:**
  - *PC DOS:* software double-Bresenham span fill; single-color polygons use the VGA plane mask to write four planes per byte (~8× faster); background copies are VRAM-to-VRAM via the VGA latches (~4×). Target 24 fps down to a 10 MHz 286 ([AW PC](https://fabiensanglard.net/another_world_polygons_PC_DOS/index.html)).
  - *Amiga:* the Blitter draws edges in line mode, flood-fills in area-fill mode into a scratch buffer, then masked-blits into each bitplane; about 50 polygons at 20 fps; restoring the background costs ~8 ms/frame ([AW Amiga](https://fabiensanglard.net/another_world_polygons_amiga500/index.html)).
- **Memory discipline:** no allocation during play, a fixed 600 KB stack allocator ([AW code review](https://fabiensanglard.net/anotherWorld_code_review/index.php)).

### 3.3 Wolfenstein 3D (1992) — raycasting
- **Visibility = one ray per screen column.** Because walls sit on an axis-aligned grid, finding a ray's first wall is cheap; distance sets the column height, with a correction for the fisheye effect ([Wolf3D](https://fabiensanglard.net/wolf3d/index.php)).
- **Cost of a full refresh.** Wolf3D redrew about 72% of the screen per frame to reach ~11 fps on a 16 MHz 386SX (cited as a comparison point) ([AW PC](https://fabiensanglard.net/another_world_polygons_PC_DOS/index.html)).
- **FizzleFade:** the death transition visits every pixel exactly once in pseudo-random order using a 17-bit maximal-length LFSR — deterministic length, no repeated work, one XOR per step ([FizzleFade](https://fabiensanglard.net/fizzlefade/index.php)).
- **iPhone port:** keeps the raycast purely as a *visibility* pass that builds a list of visible walls, then draws walls and back-to-front-sorted sprites as textured quads with hardware filtering. Removing a stray extra buffer swap halved frame time from ~20 to ~10 ms ([Wolf3D](https://fabiensanglard.net/wolf3d/index.php)).
- *(Gap: compiled scalers, VGA Mode Y and the full raycaster are in the Wolf3D Black Book, not on the site.)*

### 3.4 Doom (1993) — BSP, solid segments and visplanes
**Precomputation.** Levels are 2D; a BSP build splits them into convex subsectors made of wall segments, choosing splitters that balance the tree and limit cuts; nodes carry bounding boxes for culling ([Doom renderer](https://fabiensanglard.net/doomIphone/doomClassicRenderer.php)). Per Build's comparison, Doom's BSP build could take up to 30 minutes and froze wall geometry ([Build](https://fabiensanglard.net/duke3d/build_engine_internals.php)).

**Visibility & overdraw control.**
- Walk the BSP front to back (one dot product per node picks the near side first). The ordering is valid from anywhere, but it also sorts geometry behind the player, so frustum and bounding-box culling are still needed ([Doom renderer](https://fabiensanglard.net/doomIphone/doomClassicRenderer.php)).
- Project each wall segment's endpoints to screen X via an angle lookup table, back-face cull, and clip against a "solid segments" occlusion array (an array, Sanglard stresses, not a linked list). Only the unoccluded part is drawn, column by column ([Doom renderer](https://fabiensanglard.net/doomIphone/doomClassicRenderer.php)).
- Because the near walls fill the occlusion array first, opaque wall pixels are written once ***(inference from the front-to-back + clip design; the article doesn't state a wall overdraw figure)***. The PSX article states outright that the PC renderer got zero overdraw for walls, flats and sky ([PSX Doom](https://fabiensanglard.net/doom_psx/index.html)).

**Floors and ceilings (visplanes).** Wall top/bottom edges define, per column, the floor/ceiling areas left uncovered. These are grouped into "visplanes" keyed by height, texture and light level, then converted from columns into horizontal spans for drawing. The fixed limit of 128 visplanes (searched linearly) produced the famous overflow errors; a later fork replaced it with a hash table ([Doom renderer](https://fabiensanglard.net/doomIphone/doomClassicRenderer.php)).

**Sprites and transparency.** Things and see-through walls are drawn last, far to near; Sanglard's worst case is some pixels written three times ([Doom renderer](https://fabiensanglard.net/doomIphone/doomClassicRenderer.php)).

**Data layout.** Wall textures are stored rotated 90° so that drawing a vertical column reads texels sequentially, which makes cache lines useful ([Doom renderer](https://fabiensanglard.net/doomIphone/doomClassicRenderer.php)). Hot spots in a profile: wall column drawing, flat span drawing, masked columns ([Doom renderer](https://fabiensanglard.net/doomIphone/doomClassicRenderer.php)).

**Frame budget on real hardware.** On a 486 DX2-66, stock Doom runs ~22–33 fps depending on view size and sound; each "bigger view" or "sound on" step costs ~10%; Doom II is slower due to heavier maps ([2168 Doom](https://fabiensanglard.net/2168/doom/index.html)).

**fastDOOM (2025 retrospective).** About 30–48% faster than DOOM.EXE on the same 486, and the gain is *not* from a better compiler. It comes from skipping unchanged work (status bar, unneeded visplanes), inlining hot routines (fixed-point divide, span setup), a faster BSP traversal borrowed from the PSX port, a smaller executable that fits the 486 cache better, and choosing the right VGA path (writing directly into VRAM in Mode Y beats rendering to RAM and copying in Mode 13h) ([fastDOOM](https://fabiensanglard.net/fastdoom/index.html)).

**Hardware ports.**
- *iPhone:* Doom's pseudo-3D becomes real geometry (walls as quads, sectors tessellated once at load). The BSP walk is kept, but now only to build visibility lists and an occlusion array; draws are then sorted by texture and batched, and depth test + alpha test replace Doom's distance ordering. Palette effects become blended full-screen quads (invulnerability looks worse than the original) ([Doom iPhone](https://fabiensanglard.net/doomIphone/index.php)).
- *PSX:* no Z-buffer and affine texturing. Walls become 1-pixel columns and flats 1-pixel rows so affine error vanishes (Carmack tried big triangles first; they looked bad). Visplanes are gone, sprites are drawn unclipped (overdraw returns), the CPU data cache becomes a 1 KiB scratchpad, and VRAM fragmentation from sprites can crash the game with a "Texture Cache Overflow" ([PSX Doom](https://fabiensanglard.net/doom_psx/index.html)).

### 3.5 Build / Duke Nukem 3D (1996) — portals instead of BSP
- **Data model:** sectors and walls in flat arrays; a wall with a neighbor sector is a portal ([Build](https://fabiensanglard.net/duke3d/build_engine_internals.php)).
- **No precomputation, by design.** Skipping the BSP means walls can move and sectors can change at runtime, at the price of more work every frame ([Build](https://fabiensanglard.net/duke3d/build_engine_internals.php)).
- **Visibility:** flood from the player's sector through portals that face the player and lie in the ~90° FOV. Walls are grouped into "bunches" (connected, player-facing runs) and consumed near to far using pairwise screen-X overlap tests instead of a full sort (Silverman notes the pick isn't always truly closest, so it is double-checked) ([Build](https://fabiensanglard.net/duke3d/build_engine_internals.php)).
- **Occlusion:** two per-column arrays track the still-open top and bottom of each column. Solid walls close their columns; portals draw only the "step" walls where the neighbor's floor/ceiling differ and leave holes for later bunches. Drawing stops when every column is closed ([Build](https://fabiensanglard.net/duke3d/build_engine_internals.php)).
- **Floors/ceilings:** collected as vertical spans then converted to horizontal ones (faster to texture); slopes use a slower raytraced path ([Build](https://fabiensanglard.net/duke3d/build_engine_internals.php)).
- **Sprites:** the game animates only visible sprites (max 1024), then they are Shell-sorted and merged with transparent walls, far to near ([Build](https://fabiensanglard.net/duke3d/build_engine_internals.php)).
- **Profile:** ~93% of world rendering is solid walls; visible-surface determination costs ~0.1% of wall time ([Build](https://fabiensanglard.net/duke3d/build_engine_internals.php)). ***(Inference: visibility was nearly free relative to filling pixels — the cost was in pixels, not in deciding what to draw.)***
- **Limits:** 2D maps cap what's possible; designers faked verticality with teleporting "sector effectors" ([Duke3D](https://fabiensanglard.net/duke3d/index.php)).

### 3.6 Quake (1996) — BSP + PVS + edge-sorted spans + surface cache
**Precomputation.** A leafy BSP (splitters chosen to cut the fewest polygons), then a per-leaf PVS. Uncompressed it would be ~5 MB; zero-run-length encoding shrinks it to ~20 KB ([Quake rendition](https://fabiensanglard.net/quakeSource/quakeSourceRendition.php)). Sanglard debunks the idea that `vis` cast thousands of rays: it flood-fills through portals and clips each next portal against previous ones ([dmap](https://fabiensanglard.net/doom3/dmap.php)).

**Per frame.** Find the camera's leaf, decompress its PVS and mark visible leaves with a frame counter (so nothing has to be cleared), walk the BSP skipping unmarked nodes, frustum-test node boxes, collect leaves ([Quake rendition](https://fabiensanglard.net/quakeSource/quakeSourceRendition.php)). The frustum has four side planes and no near/far planes ([Quake rendition](https://fabiensanglard.net/quakeSource/quakeSourceRendition.php)).

**Software rasterization (shared with Quake 2; see §3.7 for details).** Global edge sorting into spans so the world has essentially zero overdraw; the Z-buffer is written but not read for the world and is used only to clip models ([Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php)).

**Assembly where it matters.** Spans are perspective-correct every 8 (or 16) pixels, with the next divide overlapped with the current pixels; the surface-cache builder uses self-modifying code to embed the colormap base and a fully unrolled loop. Abrash's figures: ~2.25 cycles per lit texel for surface building and ~7.5 cycles per pixel for texture mapping, ~10 cycles/pixel total — enough for ~40 fps at 640×400 on a Pentium 100 ([ASM](https://fabiensanglard.net/quake_asm_optimizations/index.html)).

**GL path (GLQuake / QuakeWorld).** Front-to-back BSP walk that appends polygons to per-texture chains → one bind per texture → a second pass blends lightmaps over the scene ([Quake rendition](https://fabiensanglard.net/quakeSource/quakeSourceRendition.php)). Dynamic lights mark affected polygons via a BSP walk from each light; a bit vector per surface records which lights hit it ([Quake rendition](https://fabiensanglard.net/quakeSource/quakeSourceRendition.php)).

**Real-world budget.** Pentium 75 ≈ 20 fps, Pentium 120 ≈ 30 fps (the sweet spot) at 320×200 ([Quake PC](https://fabiensanglard.net/quake_pc/quake/index.html)). DOS was ~25% faster than running under Windows 95 (48 vs 38 fps), which is why WinQuake and its fast direct-video paths existed; the best WinQuake modes got within ~6% of DOS ([WinQuake](https://fabiensanglard.net/winquake/index.html)).

**Visual costs of the GL transition.** GLQuake lost software Quake's overbright lighting (lightmaps up to 2× were clamped to 1×), so bright areas look flat; its default dynamic lights are blended spheres rather than re-lit surfaces; and palette flashes became a full-screen blended quad that costs fill rate ([GLQuake](https://fabiensanglard.net/quake_pc/glquake/index.html)).

### 3.7 Quake 2 (1997) — the most detailed renderer study on the site
**Architecture.** Two interchangeable renderer DLLs (software and OpenGL) behind one function-pointer API ([Q2 intro](https://fabiensanglard.net/quake2/index.php)).

**Software renderer** ([Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php)):
- **Frame:** find view cluster → decompress PVS → mark surfaces hit by dynamic lights (32-bit mask, so ≤32 lights) → edge-sorted world → models (Z-tested) → particles → translucent surfaces → palette blend and gamma.
- **PVS** is per *cluster* (not per leaf), compressed only on zero bytes. Frame counters again avoid clearing flags.
- **Zero-overdraw world:** visible polygons are projected into a global edge table; a scanline sweep maintains an active edge table and emits *spans* for the frontmost surface (surfaces live on a stack ordered by depth, so comparing stack addresses decides who's in front). Spans are batched per surface for cache locality.
- **Z-buffer:** 16-bit, storing 1/z (linear in screen space). Written during the world pass, read only when drawing models and sprites. Building it costs ~33% of renderer time in Sanglard's profile.
- **Lighting:** radiosity lightmaps (precomputation took up to about an hour per level). The renderer converts the stored 24-bit color to 6-bit grey (64 light levels). Lightmap texel = 16×16 world units at the top mip; four mip levels chosen from the nearest vertex's depth; lightmaps are bilinearly filtered.
- **Surface cache:** lit, mipmapped textures are rendered once into a RAM cache sized from the resolution, allocated by a wrapping "rover." Cache misses cost ~13% of renderer time.
- **Colormap:** a 256×320 table: rows 1–64 are 64 shades per palette color (texel × light → output index), the lower part is a blend table for translucency. Palette effects and gamma are table-driven (gamma precomputed rather than three `pow` calls per entry per frame).
- **Why 8-bit at all:** the renderer was originally meant to be RGB with MMX, probably dropped because MMX CPUs were rare and 8-bit frames use less bus bandwidth.
- **Models:** Gouraud-lit from a fixed light direction, interpolated between keyframes, no shadows.
- **Profile:** renderer ≈ 89% of time; ~18% in the RAM→VRAM blit, ~34% surface drawing + caching.

**OpenGL renderer** ([Q2 GL](https://fabiensanglard.net/quake2/quake2_opengl_renderer.php)):
- **What hardware removed:** the Z-buffer replaces the surface stack; GPU scan conversion replaces the edge tables; lightmaps are filtered in color on the GPU. Sanglard: zero overdraw is *no longer a goal*, because a fast rasterizer and Z-buffer RAM make overdraw cheap.
- **Result:** ~50% less code, no assembly, ~30% faster at high resolution, plus bilinear filtering and colored lighting. 600–900 polygons per frame. Sanglard reads this as the reason Quake 3 shipped without a software renderer.
- **"Resource manager, not renderer":** its job becomes sending vertices, uploading lightmap atlases (128×128 blocks packed with a rover) and setting texture state.
- **Batching:** opaque polygons are chained by lightmap atlas to minimize binds; translucent ones are still drawn back to front.
- **Multitexture vs multipass:** with multitexture, color + lightmap in one pass; otherwise two passes (color opaque, lightmap blended). Worst case per pixel: 3–4 writes (1–2 world, 1 particles, 1 full-screen flash).
- **Dynamic lights:** surfaces hit by a dynamic light get a CPU-rebuilt lightmap uploaded into a shared block; generating it is cheap, *uploading* it is very slow.
- **Model lighting:** CPU per-vertex, from a 16×256 precomputed dot-product table (orientation quantized into 16 steps).
- **Profile:** ~30% in the GL driver (immediate-mode overhead, RAM→VRAM copies); no single obvious bottleneck.

### 3.8 Rendition V1000 vs 3dfx Voodoo (1996–97) — the first hardware fork in the road
- **Rendition V1000:** a programmable MIPS-like core with microcode — arguably the first PC GPU — but **no hardware Z-buffer**; depth compare was done in software, halving its 25 Mpixel/s fill rate ([Rendition](https://fabiensanglard.net/vquake/index.html)).
- **VQuake** worked *around* that: the CPU kept Quake's span generation (still zero overdraw) and the card was used as a fast span filler that wrote Z always but read it only for enemies ([Rendition](https://fabiensanglard.net/vquake/index.html)). It was mostly CPU-independent at high resolution and well ahead of software at 640×480 (23.6 vs 15.7 fps), but bilinear filtering cost it frames ([VQuake bench](https://fabiensanglard.net/quake_pc/vquake/index.html)).
- **Voodoo 1:** two fixed-function chips (texture unit, framebuffer unit) with interleaved memory so bilinear filtering and Z-testing came at no fill-rate cost (~50 Mpixel/s claimed); the CPU still did transform, clipping and setup ([3dfx](https://fabiensanglard.net/3dfx_sst1/index.html)). Quake's color + lightmap needed two passes on Voodoo 1; Voodoo 2's second texture unit made it single-pass ([3dfx](https://fabiensanglard.net/3dfx_sst1/index.html)).
- **Why Voodoo won:** hardware Z-buffering is essential for general 3D; a programmable design pays heavily in throughput (Donovan: ~25 instructions/pixel → ~1 Mpixel/s, versus ~25 Mpixel/s for comparable fixed logic); leaning on the host CPU for setup limits scaling ([Rendition](https://fabiensanglard.net/vquake/index.html)).
- **The API story:** GLQuake used miniGL, an OpenGL subset that *any* vendor could implement, which opened the field after the single-vendor VQuake ([3dfx](https://fabiensanglard.net/3dfx_sst1/index.html)).
- Voodoo 1 GLQuake barely changes with CPU speed (≈27–34 fps at 640×480), i.e. it was GPU/pixel-bound ([GLQuake](https://fabiensanglard.net/quake_pc/glquake/index.html)).

### 3.9 Trespasser (1998) — what happens without a visibility structure
- **Renderer:** a painter's algorithm (sort far to near, rasterize once) over a quadtree-culled world, with hand-tuned 3DNow! assembly and software bump mapping ([Trespasser](https://fabiensanglard.net/trespasser/index.php)).
- **Overdraw was the main cost.** Distant mountains got drawn and then covered by building walls ([Trespasser](https://fabiensanglard.net/trespasser/index.php)).
- **Artist-placed occluders** were the patch: invisible surfaces in 3ds Max from which per-frame occlusion volumes were built. They helped, but misplacement caused popping, and procedural terrain sometimes didn't match them ([Trespasser](https://fabiensanglard.net/trespasser/index.php)).
- **Impostors:** distant objects rendered once into a cached sprite. Visible flat-to-3D switching and depth errors resulted ([Trespasser](https://fabiensanglard.net/trespasser/index.php)).
- **Shadow maps** came from instantiating the same templated rasterizer with a depth-only back end — elegant reuse ([Trespasser](https://fabiensanglard.net/trespasser/index.php)).
- **Scaling:** detail was chosen from CPU speed detected with CPUID ([Trespasser](https://fabiensanglard.net/trespasser/index.php)).

### 3.10 Quake 3 (1999) — GL-only, shaders, SMP
- Keeps Quake 2's BSP/PVS + lightmap design, now OpenGL-only, with lightmaps combined with surface textures by multitexturing ([Q3 renderer](https://fabiensanglard.net/quake3/renderer.php)).
- Adds a script-driven "shader" system on the fixed-function pipeline: scripts can deform vertices and add texture passes. Sanglard notes this layering on fixed function made it costly ([Q3 renderer](https://fabiensanglard.net/quake3/renderer.php)).
- **SMP:** a front end (decide what to draw) and back end (issue GL calls) on separate threads, communicating through a double-buffered command list; the typical stall is the front end waiting because a GL call blocked the back end ([Q3 renderer](https://fabiensanglard.net/quake3/renderer.php)).
- Rendering is triggered from the client game VM, which does entity culling before asking the engine to render ([Q3 intro](https://fabiensanglard.net/quake3/index.php)).

### 3.11 Doom 3 / id Tech 4 (2004) — unified per-pixel lighting and stencil shadows
**Philosophy.** "Unified lighting and shadows": level geometry and entities go through the same path and shaders, with no separate tricks for static vs dynamic ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php)). Carmack calls the unification a success, not a regret ([interviews](https://fabiensanglard.net/doom3/interviews.php)).

**Visibility: portals at runtime, no PVS.**
- `dmap` builds a BSP from brushes, creates portals, flood-fills from spawn points to discard the outside (a "leak" aborts the build), groups leaves into *areas* separated by designer-placed visportals, fixes T-junctions (critical because the same geometry casts stencil shadows), and writes per-area, per-material surfaces ([dmap](https://fabiensanglard.net/doom3/dmap.php)).
- Without visportals the whole map is one area and everything goes to the GPU every frame ([dmap](https://fabiensanglard.net/doom3/dmap.php)).
- At runtime, the front end finds the camera's area and flows through portals, narrowing the frustum to each portal's screen bounds ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php)). Visibility determination is only ~2.9% of front-end time ([profiling](https://fabiensanglard.net/doom3/profiling.php)).

**Precomputation that survived.** Each static light's shadow volumes are precomputed into the map file ("prelight") ([dmap](https://fabiensanglard.net/doom3/dmap.php)); each light knows which areas it touches ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php)).

**Front end.** Build the light–surface *interaction* list (including off-screen casters whose shadows reach the view), instantiate animated models and their shadow volumes, upload to VBOs, pull the far plane in for depth precision, sort draws, and compute a **per-light screen scissor rectangle** so the GPU skips pixels a light can't reach ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php)).

**Back end.**
1. **Full depth prepass** of all geometry (color cleared to black). Purpose: remove overdraw so expensive interaction shaders run once per pixel, and avoid drawing invisible shadow volumes into stencil. It costs ~5% of back-end time ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php), [profiling](https://fabiensanglard.net/doom3/profiling.php)).
2. **One additive pass per light:** stencil shadows for that light if it casts them, then the interaction shader (diffuse + normal + specular maps). Example frame: 11 light passes; a pixel touched by 5–7 lights can need ~21 texture fetches before overdraw ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php)).
3. Non-light shader passes (GUIs, screens), fog/blend lights, post ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php)).
- **No ambient term:** surfaces are visible only where a light interacts, which Sanglard gives as the reason Doom 3 is so dark ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php)).
- **Shadow method:** the released code uses depth-pass stencil shadows; the community restored depth-fail ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php)). Carmack suggested foliage should not cast volume shadows at all — use a projected blurry texture instead ([interviews](https://fabiensanglard.net/doom3/interviews.php)).
- **Paths:** five back ends for different GPU generations (GeForce 256 through ARB2) ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php)).

**Where the time went** (Mac profile): rendering ~65% of the main thread. Front end ~44% of rendering — and 91% of *that* is uploading vertex data to VBOs. Back end ~56%: ~10% swap/vsync, ~5% depth prepass, the rest shader setup and submission ([profiling](https://fabiensanglard.net/doom3/profiling.php)). ***(Inference: on the CPU side Doom 3 was limited by data movement and API overhead, not by visibility or lighting math.)***

**Threading.** The front-end/back-end split was meant to put each on its own core; driver instability (on Windows, GL can only safely draw from the thread that created the window) forced it back to one thread. Carmack later preferred rendering on the launch thread, game logic elsewhere, and Rage used a fine-grained job system ([interviews](https://fabiensanglard.net/doom3/interviews.php)).

### 3.12 Doom 3 BFG (2012) — the same renderer, re-engineered for consoles
- Same per-interaction additive design ([BFG renderer](https://fabiensanglard.net/doom3_bfg/renderer.php)).
- **Threads and jobs:** front end and back end on separate threads by default (up to four threads). The front end farms out jobs for finding interacting lights, finding shadow-casting models, and building dynamic shadow volumes. Jobs should be thousands to hundreds of thousands of cycles; workers pull jobs with atomics, not mutexes ([BFG renderer](https://fabiensanglard.net/doom3_bfg/renderer.php), [BFG threading](https://fabiensanglard.net/doom3_bfg/threading.php)).
- **Data movement fixed:** GPU skinning; a global double-buffered vertex cache replaces per-model VBOs; mapped buffers replace update calls that had stalled the GPU and limited enemy counts ([BFG renderer](https://fabiensanglard.net/doom3_bfg/renderer.php)).
- **One code path:** an abstraction layer over GL / D3D / GCM replaces the per-vendor switch statements; shaders move from ARB assembly to GLSL ([BFG renderer](https://fabiensanglard.net/doom3_bfg/renderer.php)).
- **Budget-driven compromises:** the flashlight can now be held with a weapon but casts no shadows; PC renderer settings collapsed to one console-friendly set ([BFG intro](https://fabiensanglard.net/doom3_bfg/index.php)).
- **Post effects:** back buffer copied to a texture and redrawn through a shader instead of render-to-texture ([BFG renderer](https://fabiensanglard.net/doom3_bfg/renderer.php)).
- **Further reading** Sanglard collected: Carmack's 2000 note on shadow volumes, Everitt & Kilgard's robust stencil shadows, van Waveren's shadow-volume construction and skinning papers, and the BFG technical note on "compute vs memory" ([docs](https://fabiensanglard.net/doom3_documentation/index.php)).

### 3.13 Mobile era (2009–10): his own engine and fill-rate notes
- **dEngine (iPhone):** target ≥30 fps; ~45 fps fixed-function vs ~27 fps with per-pixel bump/spec/shadows on the 3GS; one "uber-shader" with compile-time feature flags, ~10–15 shader switches per frame was fine, >60 texture switches hurt ([dEngine](https://fabiensanglard.net/dEngine/index.php)).
- **Bandwidth first:** PVRTC textures (as low as 2 bpp), vertices packed with normalized shorts (44 → 28 bytes), index reordering for the post-transform cache, RGB565 framebuffer ([dEngine](https://fabiensanglard.net/dEngine/index.php)).
- **TBDR:** PowerVR removes hidden surfaces before shading, so opaque overdraw is cheap; alpha blending defeats that ([dEngine](https://fabiensanglard.net/dEngine/index.php), [Doom iPhone](https://fabiensanglard.net/doomIphone/index.php)).
- **Fill rate doesn't scale with screens:** iPhone 4 has 4× the 3GS's pixels; the iPad has the same GPU as iPhone 4 but 28% more pixels, so Infinity Blade drops bump/spec on iPad. Its static world looks like one texture with all lighting baked in ([fillrate](https://fabiensanglard.net/fillrate_issues/)).
- **Shadow-map basics he documented:** render light depth; cull front faces in the shadow pass and add a small constant bias to fight acne; clamp-to-edge and a w>0 check against out-of-frustum artifacts; resolution matters more than linear filtering ([shadowmapping](https://fabiensanglard.net/shadowmapping/index.php)). VSM stores depth and depth², lets hardware filtering/blur do the softening and uses Chebyshev's bound; PCF must filter in the shader, which he calls a large cost ([VSM](https://fabiensanglard.net/shadowmappingVSM/index.php)).
- **Timing:** fixed simulation steps decoupled from rendering make collisions, replays and networking deterministic, at a small latency cost; he cites id's engines as using it ([timer](https://fabiensanglard.net/timer_and_framerate/index.php)).

---

## 4. Timeless lessons mapped to modern phases

### 4.1 Visibility & overdraw (≈ TI §4 "Depth prepass & visibility", §5 "Geometry")
| Classic technique | What it bought | Modern analogue *(inference)* |
|---|---|---|
| Front-to-back BSP + solid-segment / umost-dmost occlusion arrays (Doom, Build) | Each wall pixel written once | Hardware Z with front-to-back sorting; Hi-Z |
| Global edge sort → spans (Quake, Q2 software) | Zero world overdraw on a CPU | Depth prepass / visibility buffer — the "shade once" goal |
| PVS (Quake 1–3) | Cheap coarse culling, ~20 KB | Precomputed visibility, occlusion-cell data |
| Portals + visportals (Doom 3, Build) | Runtime visibility, dynamic geometry, ~3% of front-end time | Portal/cell culling, artist-placed culling volumes |
| Artist occluders (Trespasser) | Patch for a renderer with no visibility structure | Occluder meshes / culling planes — and their failure modes (pop-in when misplaced) |
| Full depth prepass before per-light shading (Doom 3) | Expensive shaders run once per pixel; no invisible shadow-volume stencil | Z-prepass; the cost question returns whenever shading is expensive |
| Per-light scissor rects (Doom 3) | Skip pixels a light can't reach | Light-volume stencil / scissor / tile bounds |

Key point from the history: **whether overdraw matters depends on what a pixel costs.** Quake 2's GL renderer explicitly abandoned zero overdraw because Z-buffered fixed-function fill was cheap ([Q2 GL](https://fabiensanglard.net/quake2/quake2_opengl_renderer.php)); Doom 3 brought back a prepass because per-pixel lighting made each shaded pixel expensive again ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php)).

### 4.2 Precomputation / baking (≈ TI §9 "GI")
- Lighting: radiosity lightmaps baked offline (Quake 2: up to ~an hour per map) ([Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php)); Infinity Blade bakes all static lighting on mobile ([fillrate](https://fabiensanglard.net/fillrate_issues/)).
- Shadows: Doom 3 precomputes static-light shadow volumes even in its "fully dynamic" engine ([dmap](https://fabiensanglard.net/doom3/dmap.php)).
- Tables: colormaps, gamma tables, dot-product tables, angle-to-X tables ([Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php), [Q2 GL](https://fabiensanglard.net/quake2/quake2_opengl_renderer.php), [Doom](https://fabiensanglard.net/doomIphone/doomClassicRenderer.php)).
- **Counterpoint:** Build deliberately skipped precomputation to allow dynamic geometry ([Build](https://fabiensanglard.net/duke3d/build_engine_internals.php)); Doom 3 deliberately unified static and dynamic lighting ([interviews](https://fabiensanglard.net/doom3/interviews.php)). Both paid for it with more per-frame work.

### 4.3 Caching across frames (≈ TI §8 "Cache static shadows")
- Quake's surface cache: build a lit surface once, reuse it until it falls out ([Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php)).
- Another World's background buffers and "bake settled objects into the background" ([AW polygons](https://fabiensanglard.net/another_world_polygons/index.html)).
- Keen's tile-ID diffing ([Keen](https://fabiensanglard.net/ega/index.html)); fastDOOM's skip-if-unchanged status bar ([fastDOOM](https://fabiensanglard.net/fastdoom/index.html)).
- Trespasser impostors — caching taken too far, causing visible artifacts ([Trespasser](https://fabiensanglard.net/trespasser/index.php)).
- ***(Inference)*** Note that none of these caches *blend history into the current image*. They reuse exact results of deterministic work and invalidate when the input changes, which is a different thing from temporal accumulation.

### 4.4 Data layout & bandwidth (≈ TI §6 "G-buffer, materials & texture packing")
- Rotated wall textures for column-order cache hits (Doom, Build) ([Doom](https://fabiensanglard.net/doomIphone/doomClassicRenderer.php), [Build](https://fabiensanglard.net/duke3d/build_engine_internals.php)).
- 8-bit frames over 24-bit to save bus bandwidth (Quake 2) ([Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php)); 16-bit 1/z depth.
- Lightmap atlases and texture chains to cut binds (Quake, Q2 GL) ([Q2 GL](https://fabiensanglard.net/quake2/quake2_opengl_renderer.php)).
- Interleaved VRAM making bilinear "free" on Voodoo vs costly on V1000 ([3dfx](https://fabiensanglard.net/3dfx_sst1/index.html), [VQuake bench](https://fabiensanglard.net/quake_pc/vquake/index.html)).
- The real cost of Doom 3's CPU side was uploading vertices; BFG fixed it with GPU skinning and a global vertex cache ([profiling](https://fabiensanglard.net/doom3/profiling.php), [BFG renderer](https://fabiensanglard.net/doom3_bfg/renderer.php)).
- Compressed textures, packed vertex attributes, RGB565 targets on mobile ([dEngine](https://fabiensanglard.net/dEngine/index.php)).
- Texture memory as a hard budget: PSX Doom crashes when sprites fragment VRAM ([PSX Doom](https://fabiensanglard.net/doom_psx/index.html)).

### 4.5 Fixed budgets (≈ TI §1 "Targets")
- Every engine on the site had a hard frame-rate target on named hardware: Another World 20–24 fps down to a 286 ([AW PC](https://fabiensanglard.net/another_world_polygons_PC_DOS/index.html)); Quake ~30 fps on a P120 ([Quake PC](https://fabiensanglard.net/quake_pc/quake/index.html)); Doom 3's async renderer loop sleeps for a 60 Hz tick ([Doom 3](https://fabiensanglard.net/doom3/index.php)); dEngine never below 30 fps ([dEngine](https://fabiensanglard.net/dEngine/index.php)).
- Budgets forced explicit hard limits (128 visplanes, 1024 sprites, 32 dynamic lights) rather than graceful degradation ([Doom](https://fabiensanglard.net/doomIphone/doomClassicRenderer.php), [Build](https://fabiensanglard.net/duke3d/build_engine_internals.php), [Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php)).
- When the budget is exceeded, features are cut, not smeared: Infinity Blade drops bump/spec on iPad, his own SHMUP engine dropped fog to hold 60 fps, BFG's flashlight loses its shadows ([fillrate](https://fabiensanglard.net/fillrate_issues/), [BFG intro](https://fabiensanglard.net/doom3_bfg/index.php)).

### 4.6 Profile before you optimize
- Sanglard profiles nearly every engine he reviews, and the findings are routinely counter-intuitive: Q2 software spends a third of its time building the Z-buffer and ~18% blitting ([Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php)); Q2 GL spends ~30% in the driver ([Q2 GL](https://fabiensanglard.net/quake2/quake2_opengl_renderer.php)); Doom 3's front end is 91% VBO upload ([profiling](https://fabiensanglard.net/doom3/profiling.php)); Build's visibility is ~0.1% of wall cost ([Build](https://fabiensanglard.net/duke3d/build_engine_internals.php)).
- fastDOOM's method — time all 52 releases and all 3,042 commits — shows which changes actually helped ([fastDOOM](https://fabiensanglard.net/fastdoom/index.html)).

---

## 5. Agreement and disagreement with Threat Interactive

References in **[TI §n]** point to sections of [RENDERING-PHILOSOPHY.md](../RENDERING-PHILOSOPHY.md). Sanglard never discusses TI, TAA or Unreal; this whole section is ***(inference)*** — my reading of where the history supports or cuts against TI's positions.

### 5.1 Where the classic engines support TI

1. **Hardware Z-rejection is sacred.** TI's case against Nanite starts from "the software rasterizer has no hardware Z-test" [TI §5]. The Rendition story is a 1996 version of the same argument: a flexible, programmable chip without hardware Z lost to a fixed-function chip whose Z-test cost nothing, and Rendition's own engineer quantified programmability as a ~25× throughput penalty ([Rendition](https://fabiensanglard.net/vquake/index.html)). The analogy isn't exact — Nanite's raster is compute on a GPU that still has hardware Z for everything else — but the lesson "don't give up the free fixed-function path lightly" is the same.

2. **Shade each pixel once; overdraw is a first-class metric.** TI's prepass/overdraw focus [TI §4–5] matches the zero-overdraw obsession of Doom, Build and Quake, Trespasser's verdict that overdraw was its main cost ([Trespasser](https://fabiensanglard.net/trespasser/index.php)), and Doom 3's reason for its prepass: keep expensive shaders off hidden pixels ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php)).

3. **Bound lighting to where light can reach.** Doom 3's per-light scissor rectangles and portal-limited light areas ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php)) are the ancestor of TI's preferred stencil-bounded light volumes [TI §7].

4. **Precompute for static worlds.** Every id engine through Quake 3 baked visibility and lighting, and Infinity Blade baked everything to survive iPad fill rate ([fillrate](https://fabiensanglard.net/fillrate_issues/)). This supports TI's "mostly static → precompute" stance [TI §9]. Even Doom 3 precomputed static shadow volumes ([dmap](https://fabiensanglard.net/doom3/dmap.php)).

5. **Artist-authored visibility helpers.** Trespasser's occluders and Doom 3's visportals are content-side culling tools — in the spirit of TI's artist-placed culling planes [TI §4]. They also carry the warning TI doesn't dwell on: misplaced occluders cause pop-in ([Trespasser](https://fabiensanglard.net/trespasser/index.php)), and a missing visportal means the entire map is sent to the GPU ([dmap](https://fabiensanglard.net/doom3/dmap.php)).

6. **Cache static work, redraw only the changes.** TI praises Black Ops III's cached static shadows [TI §8]. The same idea runs through Keen, Another World, the Quake surface cache and fastDOOM ([Keen](https://fabiensanglard.net/ega/index.html), [AW polygons](https://fabiensanglard.net/another_world_polygons/index.html), [Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php), [fastDOOM](https://fabiensanglard.net/fastdoom/index.html)).

7. **Lookup tables instead of bandwidth.** Fox Engine's material-ID → BRDF lookup [TI §6] is a modern cousin of Quake's colormap, where an 8-bit index plus a light level selects the output color ([Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php)). Both trade a small table for per-pixel storage.

8. **Compact formats and texture count matter.** TI's "pixel shading is memory-bound" model [TI §2, §6] fits Sanglard's findings that the bus, blits, uploads and texture fetches, not ALU, dominate: 8-bit frames for bandwidth ([Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php)), Doom 3's ~21 fetches per multi-lit pixel ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php)), and dEngine's "bandwidth and blending over ALU" ([dEngine](https://fabiensanglard.net/dEngine/index.php)).

9. **Deterministic, single-frame images.** None of these engines accumulate history across frames. Each frame is fully resolved, and expensive effects are *cut* when over budget rather than undersampled and hidden ([fillrate](https://fabiensanglard.net/fillrate_issues/), [BFG intro](https://fabiensanglard.net/doom3_bfg/index.php)). That matches TI's "every effect self-resolves" principle [TI §14] — though the era simply had no TAA to be tempted by.

10. **Vendor-neutral APIs win.** TI rejects proprietary baselines [TI §1]. In Sanglard's telling, GLQuake's miniGL — a subset any vendor could implement — opened the market after the Rendition-only VQuake ([3dfx](https://fabiensanglard.net/3dfx_sst1/index.html)), and BFG collapsed per-vendor code paths into one abstraction ([BFG renderer](https://fabiensanglard.net/doom3_bfg/renderer.php)). (Glide itself was proprietary, so the period also shows proprietary APIs can win for a while.)

11. **Name your hardware and resolution, and benchmark in milliseconds or fps on it.** Sanglard's Quake PC series does exactly what TI asks [TI §1]: fixed CPU, card, resolution and timedemo, varied one at a time ([Quake PC](https://fabiensanglard.net/quake_pc/quake/index.html), [VQuake bench](https://fabiensanglard.net/quake_pc/vquake/index.html), [GLQuake](https://fabiensanglard.net/quake_pc/glquake/index.html)).

12. **Don't move CPU problems to the GPU, or vice versa — find the real one.** TI warns against GPU-driven designs that hide CPU bloat [TI §17]. Doom 3's profile shows the CPU side limited by uploads and driver submission, and BFG fixed that with data-path changes (GPU skinning, global vertex cache, mapped buffers), not by adding more GPU work ([profiling](https://fabiensanglard.net/doom3/profiling.php), [BFG renderer](https://fabiensanglard.net/doom3_bfg/renderer.php)).

### 5.2 Where the classic engines contradict or complicate TI

1. **Lightmaps.** TI calls lightmaps the *wrong* bake (VRAM, leaks, poor interactivity) and prefers relit probes [TI §9]. For the Quake lineage, lightmaps were the right bake: compact (6-bit grey at 16-unit texels), cheap to filter, and surface-cached ([Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php)). Their weaknesses showed up exactly where TI says they do — dynamic lights required slow lightmap re-uploads ([Q2 GL](https://fabiensanglard.net/quake2/quake2_opengl_renderer.php)), and GLQuake lost the overbright range ([GLQuake](https://fabiensanglard.net/quake_pc/glquake/index.html)). So the history agrees on the *problems* but shows lightmaps were optimal under 1990s memory budgets.

2. **Full vs partial prepass.** TI wants a *partial*, textureless prepass of big occluders, ≤0.3 ms, and calls full prepasses over 1 ms a no-go [TI §4]. Doom 3 used a full prepass of all geometry, and it cost only ~5% of back-end time ([profiling](https://fabiensanglard.net/doom3/profiling.php)) because it also served the stencil-shadow pass. With per-light multipass shading, a full prepass pays for itself. This doesn't refute TI, but it shows the right prepass scope depends on how many times each pixel will later be shaded.

3. **Overdraw is sometimes the right trade.** Quake 2's GL renderer deliberately stopped caring about overdraw because Z-buffered hardware fill was cheap, and got simpler and faster ([Q2 GL](https://fabiensanglard.net/quake2/quake2_opengl_renderer.php)). Another World accepted heavy overdraw and cached it away ([AW polygons](https://fabiensanglard.net/another_world_polygons/index.html)). TBDR mobile GPUs remove opaque overdraw before shading ([dEngine](https://fabiensanglard.net/dEngine/index.php)). TI's overdraw focus is right for expensive deferred materials on desktop GPUs; it is not universal.

4. **Unified dynamic lighting as a design goal.** Carmack's Doom 3 thesis — one lighting path for static and dynamic, no special cases — is exactly the "Fortnite-style fully dynamic" philosophy TI blames UE5 for [TI §1, §9]. Carmack called it a success ([interviews](https://fabiensanglard.net/doom3/interviews.php)). It also had the costs TI would predict: no ambient (a famously dark game), N additive passes per pixel, ~21 texture fetches per multi-lit pixel, foliage that couldn't cast proper shadows, and a flashlight that later had to give up its shadows to fit console budgets ([Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php), [interviews](https://fabiensanglard.net/doom3/interviews.php), [BFG intro](https://fabiensanglard.net/doom3_bfg/index.php)). It is a precedent on both sides: a respected engineer made TI's "wrong" choice on purpose, and paid TI's predicted price.

5. **Shadow volumes vs shadow maps.** TI is firmly pro-shadow-map [TI §8]. Doom 3's stencil volumes gave pixel-exact hard shadows with no resolution or bias issues, at the cost of silhouette work on the CPU, T-junction-sensitive geometry and fill-heavy volumes ([dmap](https://fabiensanglard.net/doom3/dmap.php), [Doom 3 renderer](https://fabiensanglard.net/doom3/renderer.php)). The industry later followed TI's side; BFG still kept volumes but moved their construction into jobs ([BFG renderer](https://fabiensanglard.net/doom3_bfg/renderer.php)).

6. **Programmability vs fixed function.** TI argues hardware RT is a "scam" and that vendor-agnostic *compute* RT is viable [TI §12]. The V1000 story cuts the other way: in that generation, the general-purpose design lost to dedicated hardware on throughput ([Rendition](https://fabiensanglard.net/vquake/index.html)). Whether that holds for RT today is a separate question, but history favors fixed function when the workload is uniform and high-volume.

7. **Approximations that trade correctness for speed.** Quake's perspective correction only every 8–16 pixels, Quake 2's 64 light levels, PSX Doom's affine-hiding strips ([ASM](https://fabiensanglard.net/quake_asm_optimizations/index.html), [Q2 software](https://fabiensanglard.net/quake2/quake2_software_renderer.php), [PSX Doom](https://fabiensanglard.net/doom_psx/index.html)) were accepted approximations. TI's own rule — "quality per millisecond" [TI §1] — would approve them, since they were spatially stable. But PSX Doom's 1-pixel-wide columns would be the worst case for TI's quad-overdraw metric on a modern GPU [TI §5]. Good geometry for one GPU can be terrible for another.

8. **Impostors and LODs.** TI endorses LODs and impostor atlases for far shadows/foliage [TI §5, §8]. Trespasser shows the failure mode of crude impostors — visible flat-to-3D switching and depth errors ([Trespasser](https://fabiensanglard.net/trespasser/index.php)) — a reminder that transitions need the careful handling TI describes (dithered, shadow-synced).

### 5.3 Summary table

| Topic | TI position | Classic-engine evidence | Verdict *(inference)* |
|---|---|---|---|
| Hardware Z / overdraw | Keep hardware Z; shade once | Rendition vs Voodoo; Doom 3 prepass; zero-overdraw span renderers | **Supports** |
| Prepass scope | Partial, ≤0.3 ms | Doom 3 full prepass, ~5% of back end, doubles as shadow setup | **Complicates** (depends on shading passes) |
| Light bounds | Stencil volumes | Doom 3 scissor rects + portal-limited lights | **Supports** |
| Static world → bake | Yes (probes) | All pre-Doom 3 id engines; Infinity Blade | **Supports** baking |
| Lightmaps | Wrong bake | Right bake in the 90s; dynamic-light and overbright problems | **Mixed** |
| Fully dynamic unified lighting | Wrong for static games | Doom 3 chose it deliberately and paid in passes, darkness, cut features | **Precedent for both sides** |
| Shadow method | Shadow maps | Doom 3 stencil volumes; later industry moved to maps | **Mostly supports** |
| Caching static work | Yes | Surface cache, background buffers, dirty tiles | **Supports** |
| Temporal accumulation | Minimal | None used; cut features instead | **Supports** (by absence) |
| Vendor-neutral baseline | Yes | miniGL vs VQuake; BFG abstraction | **Supports** (with Glide as counterexample) |
| Programmable vs fixed | Compute RT viable | V1000 lost on throughput | **Contradicts** (for that era) |
| Profiling discipline | Per-pass ms on named hardware | Sanglard's per-function profiles, benchmark tables | **Supports** |
