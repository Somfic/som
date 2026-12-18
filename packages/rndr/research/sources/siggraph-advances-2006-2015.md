# SIGGRAPH "Advances in Real-Time Rendering in Games", 2006–2015

A phase-by-phase reading of the first ten years of the SIGGRAPH *Advances in Real-Time Rendering* course (organised by Natalya Tatarchuk), set against the companion document [RENDERING-PHILOSOPHY.md](../RENDERING-PHILOSOPHY.md) on Threat Interactive (TI).

**Method.**
- I read each year's course page, which lists the talks with abstracts.
- Where a slide deck or course-notes PDF could be downloaded, I extracted its text, including PowerPoint speaker notes, and searched it for the technique, the reported costs, the hardware and the caveats the authors raise.
- 52 of the 82 talks were read this way, and 3 more through a secondary source (author blog, GDC companion deck, SlideShare copy). The other 27 are summarised from their abstracts, and the table says so.
- Everything here is paraphrased. Short quoted phrases are coined terms or slide titles only.

**Conventions.**
- Every claim links to the talk's course page or deck.
- *(inference)* marks my own reading, as opposed to something the speakers said.
- Costs are given as reported, with the hardware the authors named. A 2010 console millisecond is not comparable to a 2015 PS4 millisecond, so do not compare costs across rows without adjusting.

**Course pages:**
- [2006](https://advances.realtimerendering.com/s2006/index.html)
- [2007](https://advances.realtimerendering.com/s2007/index.html)
- [2008](https://advances.realtimerendering.com/s2008/index.html)
- [2009](https://advances.realtimerendering.com/s2009/index.html)
- [2010](https://advances.realtimerendering.com/s2010/index.html)
- [2011](https://advances.realtimerendering.com/s2011/index.html)
- [2012](https://advances.realtimerendering.com/s2012/index.html)
- [2013](https://advances.realtimerendering.com/s2013/index.html)
- [2014](https://advances.realtimerendering.com/s2014/index.html)
- [2015](https://advances.realtimerendering.com/s2015/index.html)

The index is at <https://advances.realtimerendering.com/>; the `www.` host serves the same pages.

---

## 1. Every talk, 2006–2015

The table leaves out the organiser's yearly introductions and the panels. "Read" marks talks whose slides or notes were text-searched. "Abstract" marks talks known only from the course page, because the deck was too large to fetch in this session or its text could not be extracted. Three talks are marked with the secondary source used in place of the deck (author blog, GDC companion deck, SlideShare copy). The tally is 52 Read, 27 Abstract and 3 secondary.

| # | Year | Talk | Speakers | Studio / game | Topic | Source |
|---|---|---|---|---|---|---|

| 1 | 2006 | [Out-of-Core Rendering of Large Meshes with Progressive Buffers](https://advances.realtimerendering.com/s2006/Chapter1-Out-of-Core_Rendering_of_Large_Meshes_with_Progressive_Buffers.pdf) | P. Sander | ATI research | Geometry/LOD | Read |
| 2 | 2006 | [Animated Skybox Rendering and Lighting Techniques](https://advances.realtimerendering.com/s2006/Sander-Parthenon.pdf) | P. Sander | ATI *Parthenon* demo | Sky/HDR | Abstract |
| 3 | 2006 | [Artist-Directable Real-Time Rain Rendering in City Environments](https://advances.realtimerendering.com/s2006/Tatarchuk-Rain.pdf) | N. Tatarchuk | ATI *ToyShop* demo | VFX/reflections | Read |
| 4 | 2006 | [Rendering Gooey Materials with Multiple Layers](https://advances.realtimerendering.com/s2006/Oat-RenderingGooeyMaterials.pdf) | C. Oat | ATI | Materials | Abstract |
| 5 | 2006 | [Parallax Occlusion Mapping for Detailed Surface Rendering](https://advances.realtimerendering.com/s2006/Tatarchuk-POM.pdf) | N. Tatarchuk | ATI | Geometry detail | Read |
| 6 | 2006 | [Real-time Atmospheric Effects in Games](https://advances.realtimerendering.com/s2006/Wenzel-Real-time_Atmospheric_Effects_in_Games.pdf) | C. Wenzel | Crytek (Crysis) | Sky/fog | Abstract |
| 7 | 2006 | [Shading in Valve's Source Engine](https://advances.realtimerendering.com/s2006/Chapter7-Shading_in_Valve%27s_Source_Engine.pdf) | J. Mitchell (+ G. McTaggart, C. Green) | Valve (Half-Life 2) | Lighting/GI | Read |
| 8 | 2006 | [Ambient Aperture Lighting](https://advances.realtimerendering.com/s2006/Oat-AmbientApetureLighting.pdf) | C. Oat | ATI | GI/shadows | Abstract |
| 9 | 2006 | [Fast Approximations for Global Illumination on Dynamic Scenes](https://advances.realtimerendering.com/s2006/Evans-Fast_Approximations_for_Lighting_of_Dynamic_Scenes-print.pdf) | A. Evans | Bluespoon | GI/AO | Abstract |
| 10 | 2007 | [Real-Time Particle Systems on the GPU in Dynamic Environments](https://advances.realtimerendering.com/s2007/Drone-Real-Time_Particles_Systems_on_the_GPU_in_Dynamic_Environments%28Siggraph07%29.pdf) | S. Drone | Microsoft | VFX | Abstract |
| 11 | 2007 | [Dynamic Deformation Textures](https://advances.realtimerendering.com/s2007/index.html) | N. Galoppo | UNC | Simulation | Abstract |
| 12 | 2007 | [Surface Detail Maps with Soft Self-Shadowing](https://advances.realtimerendering.com/s2007/Green-Surface_Detail_Maps_with_Soft_Self-Shadowing%28Siggraph07%20Course%20Notes%29.pdf) | C. Green | Valve | Materials/AO | Read |
| 13 | 2007 | [Simple, Fast Vector Texture Maps (improved alpha-tested magnification)](https://advances.realtimerendering.com/s2007/Green-Improved_Alpha-Tested_Magnification_for_Vector_Textures_and_Special_Effects%28Siggraph07%29.pdf) | C. Green | Valve (TF2) | Alpha test/UI | Abstract |
| 14 | 2007 | [Real-Time Tessellation on GPU](https://advances.realtimerendering.com/s2007/Tatarchuk-Tessellation%28Siggraph07%29.pdf) | N. Tatarchuk | AMD | Geometry | Abstract |
| 15 | 2007 | [Tessellation in Viva Piñata](https://advances.realtimerendering.com/s2007/Boulton-PinataTessellation%28Siggraph07%29.pdf) | M. Boulton | Rare (Xbox 360) | Geometry/LOD | Abstract |
| 16 | 2007 | [Illustrative Rendering in Team Fortress 2](https://advances.realtimerendering.com/s2007/Mitchell-IllustrativeRenderingInTF2%28Siggraph07%20Course%20Notes%29.pdf) | J. Mitchell et al. | Valve (TF2) | Stylised shading | Read |
| 17 | 2007 | [Frostbite Rendering Architecture and Terrain Rendering](https://advances.realtimerendering.com/s2007/Andersson-TerrainRendering%28Siggraph07%29-CourseNotes.pdf) | J. Andersson | DICE (Frostbite 1) | Architecture/terrain | Read |
| 18 | 2007 | [Animated Wrinkle Maps](https://advances.realtimerendering.com/s2007/Oat-Wrinkles%28Siggraph07%29.pdf) | C. Oat | AMD | Characters | Abstract |
| 19 | 2007 | [Finding Next Gen – CryEngine 2](https://advances.realtimerendering.com/s2007/Mittring-Finding_NextGen_CryEngine2%28Siggraph07%20Course%20Notes%29.pdf) | M. Mittring | Crytek (Crysis) | Frame/prepass/SSAO/shadows | Read |
| 20 | 2008 | [Lighting and Material of Halo 3](https://advances.realtimerendering.com/s2008/SIGGRAPH-Lighting%20of%20Halo%203.pdf) | H. Chen | Bungie | Lighting/GI (SH lightmaps) | Read |
| 21 | 2008 | [Advanced Virtual Texture Topics](https://advances.realtimerendering.com/s2008/SIGGRAPH%202008%20-%20Advanced%20virtual%20texture%20topics.pdf) | M. Mittring | Crytek | Textures | Read |
| 22 | 2008 | [March of the Froblins (crowds on GPU)](https://advances.realtimerendering.com/s2008/SIGGRAPH2008%20-%20March%20of%20the%20Froblins.pdf) | J. Shopf, J. Barczak, C. Oat, N. Tatarchuk | AMD demo | Culling/LOD/crowds | Abstract |
| 23 | 2008 | [Using Wavelets with Current and Future Hardware](https://advances.realtimerendering.com/s2008/SIGGRAPH%202008%20-%20Using%20wavelets%20with%20current%20and%20future%20hardware.pdf) | M. Boulton | Rare | Data compression | Abstract |
| 24 | 2008 | [Rendering Techniques from StarCraft II](https://advances.realtimerendering.com/s2008/SIGGRAPH2008%20-%20StarCraftII.pdf) | D. Filion, R. McNaughton | Blizzard | Deferred/SSAO/DOF | Read |
| 25 | 2009 | [Lighting Research at Bungie](https://advances.realtimerendering.com/s2009/SIGGRAPH%202009%20-%20Lighting%20Research%20at%20Bungie.pdf) | H. Chen, N. Tatarchuk | Bungie | Sky/shadows/precomputed GI | Read |
| 26 | 2009 | [Light Propagation Volumes in CryEngine 3](https://advances.realtimerendering.com/s2009/Light_Propagation_Volumes.pdf) | A. Kaplanyan | Crytek | Dynamic GI | Read |
| 27 | 2009 | [The Light Pre-Pass Renderer](https://advances.realtimerendering.com/s2009/LightPrePass.ppt) | W. Engel | Rockstar | Deferred lighting | Read |
| 28 | 2009 | [Rendering Technology at Black Rock Studio](https://advances.realtimerendering.com/s2009/Siggraph2009-BlackRock.pptx) | J. Moore, D. Jefferies | Black Rock (Pure) | Foliage/MSAA/irradiance | Read |
| 29 | 2009 | [When Fuzzy is Good: Advances in Filtering Techniques](https://advances.realtimerendering.com/s2009/Yang-AMD%28Siggraph2009%29.pptx) | J. Yang | AMD | AA resolves/DOF | Read |
| 30 | 2009 | [Graphics Engine Postmortem from LittleBigPlanet](https://advances.realtimerendering.com/s2009/final_alex_siggraph.ppt) | A. Evans | Media Molecule | Engine postmortem | Read |
| 31 | 2010 | [Rendering Techniques in Toy Story 3](https://advances.realtimerendering.com/s2010/Ownby,Hall%20and%20Hall%20-%20Toystory3%20%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf) | J.-P. Ownby, R. Hall, C. Hall | Avalanche (Disney) | Lighting/shadows/AO | Read |
| 32 | 2010 | [A Real-Time Radiosity Architecture for Video Games](https://advances.realtimerendering.com/s2010/Martin-Einarsson-RadiosityArchitecture%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf) | S. Martin, P. Einarsson | Geomerics / DICE (Enlighten in Frostbite) | GI | Read |
| 33 | 2010 | [OIT and Indirect Illumination using Direct3D 11](https://advances.realtimerendering.com/s2010/Yang,%20McKee%20-%20OIT%20and%20Indirect%20Shadows%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf) | J. Yang, J. McKee | AMD | Transparency/GI | Abstract |
| 34 | 2010 | [CryENGINE 3: Reaching the Speed of Light](https://advances.realtimerendering.com/s2010/Kaplanyan-CryEngine3%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf) | A. Kaplanyan | Crytek | G-buffer/deferred/textures | Read |
| 35 | 2010 | [Sample Distribution Shadow Maps](https://advances.realtimerendering.com/s2010/Lauritzen-SDSM%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf) | A. Lauritzen | Intel | Shadows | Read |
| 36 | 2010 | [Adaptive Volumetric Shadow Maps](https://advances.realtimerendering.com/s2010/Salvi-AVSM%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf) | M. Salvi | Intel | Shadows/transparency | Abstract |
| 37 | 2010 | [Uncharted 2: Character Lighting and Shading](https://advances.realtimerendering.com/s2010/Hable-Uncharted2%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf) | J. Hable | Naughty Dog | Characters/skin | Read |
| 38 | 2010 | [Destruction Masking in Frostbite 2](https://advances.realtimerendering.com/s2010/Kihl-Destruction%20in%20Frostbite%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf) | R. Kihl | DICE | Decals/materials | Abstract |
| 39 | 2010 | [Water Flow in Portal 2](https://advances.realtimerendering.com/s2010/Vlachos-Waterflow%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf) | A. Vlachos | Valve | Materials/VFX | Abstract |
| 40 | 2011 | [Making Game Worlds from Polygon Soup](https://advances.realtimerendering.com/s2011/Chen,%20Silvennoinen,%20Tatarchuk%20-%20Polygon%20Soup%20Worlds%20%28Siggraph%202011%20Advances%20in%20Real-Time%20Rendering%20Course%29.pptx) | H. Chen, A. Silvennoinen, N. Tatarchuk | Bungie / Umbra | Visibility/culling | Read |
| 41 | 2011 | [Rendering in Cars 2](https://advances.realtimerendering.com/s2011/index.html) | C. Hall, R. Hall, D. Edwards | Avalanche (Disney) | Post on SPU/stereo | Abstract |
| 42 | 2011 | [Secrets of CryENGINE 3 Graphics Technology](https://advances.realtimerendering.com/s2011/index.html) | T. Sousa, N. Kasyan, N. Schulz | Crytek (Crysis 2) | Deferred lighting/shadows/AA | Abstract |
| 43 | 2011 | [Two Uses of Voxels in LittleBigPlanet 2](https://advances.realtimerendering.com/s2011/Evans,%20Kirczenow%20-%20Voxels%20in%20LBP2%20%28Siggraph%202011%20Advances%20in%20Real-Time%20Rendering%20Course%29.pdf) | A. Evans, A. Kirczenow | Media Molecule | Voxels/VFX | Abstract |
| 44 | 2011 | [More Performance! Five Rendering Ideas from BF3 and NFS: The Run](https://advances.realtimerendering.com/s2011/White,%20BarreBrisebois-%20Rendering%20in%20BF3%20%28Siggraph%202011%20Advances%20in%20Real-Time%20Rendering%20Course%29.pdf) | J. White, C. Barré-Brisebois | EA (Frostbite 2) | Bokeh/shadows/SSAO | Read |
| 45 | 2011 | [Physically-Based Lighting in Call of Duty: Black Ops](https://advances.realtimerendering.com/s2011/Lazarov-Physically-Based-Lighting-in-Black-Ops%20%28Siggraph%202011%20Advances%20in%20Real-Time%20Rendering%20Course%29.pptx) | D. Lazarov | Treyarch | PBR/BRDF/specular AA | Read |
| 46 | 2011 | [Real-Time Image Quilting](https://advances.realtimerendering.com/s2011/Malan%20-%20Real-time%20Texture%20Quilting%20%28Siggraph%202011%20Advances%20in%20Real-Time%20Rendering%20Course%29.pptx) | H. Malan | CCP | Texturing | Abstract |
| 47 | 2011 | [Dynamic Lighting in God of War 3](https://advances.realtimerendering.com/s2011/Filipov%20-%20Dynamic%20Lights%20in%20GOW3%20%28Siggraph%202011%20Advances%20in%20Real-Time%20Rendering%20Course%29.pptx) | V. Filippov | Sony Santa Monica | Forward lighting on SPU | Read |
| 48 | 2011 | [Pre-Integrated Skin Shading](https://advances.realtimerendering.com/s2011/Penner%20-%20Pre-Integrated%20Skin%20Rendering%20%28Siggraph%202011%20Advances%20in%20Real-Time%20Rendering%20Course%29.pptx) | E. Penner | EA | Skin/shadows | Read |
| 49 | 2012 | [Scalable High Quality Motion Blur and Ambient Occlusion](https://advances.realtimerendering.com/s2012/Vicarious%20Visions/Vicarious%20Visions%20Siggraph%202012.pdf) | P. Hennessy | Vicarious Visions | Motion blur/AO | Read |
| 50 | 2012 | [Real-Time GI and Reflections in Dust 514](https://advances.realtimerendering.com/s2012/CCP/Malan-Dust_514_GI_reflections%28Siggraph2012%29.pptx) | H. Malan | CCP (PS3) | GI/reflections/temporal upscale | Read |
| 51 | 2012 | [Separable Subsurface Scattering and Photorealistic Eyes](https://advances.realtimerendering.com/s2012/activision/Jimenez-Separable_Subsurface_Scattering_and_Eye_Rendering%28Siggraph2012%29.pptx) | J. Jimenez | Activision | Skin/eyes | Abstract |
| 52 | 2012 | [Accelerating Rendering Pipelines Using Bidirectional Iterative Reprojection](https://advances.realtimerendering.com/s2012/bosch/Bidirectional%20Iterative%20Reprojection%28Siggraph2012%29.pptx) | L. Yang, H. Bowles | Bosch / Gobo | Reprojection | Abstract |
| 53 | 2012 | [CSM Scrolling](https://advances.realtimerendering.com/s2012/insomniac/Acton-CSM_Scrolling%28Siggraph2012%29.pdf) | M. Acton (M. Day, A. Hastings) | Insomniac | Shadow caching | Read |
| 54 | 2012 | [The Technology Behind the UE4 Elemental Demo](https://advances.realtimerendering.com/s2012/Epic/The%20Technology%20Behind%20the%20Elemental%20Demo%2016x9.pptx) | M. Mittring | Epic | Deferred/SVOGI/post | Read |
| 55 | 2012 | [Rock-Solid Shading](https://advances.realtimerendering.com/s2012/Ubisoft/Rock-Solid%20Shading.pdf) | S. Hill, D. Baker | Ubisoft / Firaxis | Specular AA | Read |
| 56 | 2012 | [Dynamic Sand Simulation and Rendering in Journey](https://advances.realtimerendering.com/s2012/thatgamecompany/SandRenderingInJourney_thatgamecompany.pptx) | J. Edwards | thatgamecompany | Materials/sparkle | Abstract |
| 57 | 2012 | [Graphics Gems for Games: Findings from Avalanche](https://advances.realtimerendering.com/s2012/Avalanche/Persson_GraphicsGemsForGames.pptx) | E. Persson | Avalanche (Just Cause 2) | Fill-rate/instancing/AA | Read |
| 58 | 2013 | [Mythic Science Fiction in Real-Time: Destiny Rendering Engine](https://advances.realtimerendering.com/s2013/Tatarchuk-Destiny-SIGGRAPH2013.pdf) | N. Tatarchuk (C. Tchou, J. Venzon) | Bungie | Deferred/G-buffer | Read |
| 59 | 2013 | [Pixel Synchronization](https://advances.realtimerendering.com/s2013/2013-07-23-SIGGRAPH-PixelSync.pdf) | M. Salvi | Intel | OIT/programmable blend | Abstract |
| 60 | 2013 | [Practical Clustered Deferred and Forward Shading](https://advances.realtimerendering.com/s2013/Olsson-SIGGRAPH_2013.pptx) | O. Olsson, E. Persson | Chalmers / Avalanche | Light culling | Read |
| 61 | 2013 | [The REDengine 3 Character Pipeline](https://advances.realtimerendering.com/s2013/ppt_Sig2013_CDPR_Characters_v10.ppt) | B. Török, K. Krzyścin | CD Projekt RED | Characters/Forward+ | Read |
| 62 | 2013 | [Oceans on a Shoestring](https://advances.realtimerendering.com/s2013/OceanShoestring_SIGGRAPH2013_Online.pptx) | H. Bowles | Studio Gobo | Water | Abstract |
| 63 | 2013 | [Graphics Gems from CryENGINE 3](https://advances.realtimerendering.com/s2013/Sousa_Graphics_Gems_CryENGINE3.pptx) | T. Sousa | Crytek (Crysis 3 / Ryse) | MSAA/SMAA 1TX/DOF/MB | Read |
| 64 | 2014 | [Next Generation Post Processing in CoD: Advanced Warfare](https://advances.realtimerendering.com/s2014/sledgehammer/Next-Generation-Post-Processing-in-Call-of-Duty-Advanced-Warfare-v17.pptx) | J. Jimenez | Sledgehammer / Activision | Post (MB, DOF, bloom, shadows filter) | Abstract + author blog |
| 65 | 2014 | [High-Quality Temporal Supersampling](https://advances.realtimerendering.com/s2014/epic/TemporalAA.pptx) | B. Karis | Epic (UE4) | TAA | Read |
| 66 | 2014 | [Rendering Techniques in Ryse: Son of Rome](https://advances.realtimerendering.com/s2014/crytek/Sigg14_Schulz_Mader_Ryse_Rendering_Techniques.pptx) | N. Schulz, T. Mader | Crytek (Xbox One) | PBR/AA/shadows/AO | Read |
| 67 | 2014 | [Hybrid Reconstruction Anti-Aliasing](https://advances.realtimerendering.com/s2014/drobot/HRAA_notes_final.pdf) | M. Drobot | Ubisoft Montreal | AA (coverage + temporal) | Read |
| 68 | 2014 | [Volumetric Fog (Assassin's Creed IV)](https://advances.realtimerendering.com/s2014/wronski/bwronski_volumetric_fog_siggraph2014.pdf) | B. Wronski | Ubisoft Montreal | Volumetrics | Read |
| 69 | 2014 | [Real-Time Lighting via Light Linked List](https://advances.realtimerendering.com/s2014/insomniac/Light%20Linked%20List.pptx) | A. Bezrati | Insomniac | Light culling/transparency | Read |
| 70 | 2014 | [Reflection System in Thief](https://advances.realtimerendering.com/s2014/eidos/eidos_siggraph_2014.pptx) | P. Sikachev, N. Longchamps | Eidos Montréal | Reflections | Read |
| 71 | 2014 | [Tessellation in Call of Duty: Ghosts](https://advances.realtimerendering.com/s2014/wade/siggraph_2014_tessellation_in_call_of_duty_ghosts.pdf) | W. Brainerd | Infinity Ward / Activision | Geometry | Read |
| 72 | 2014 | [Reflections and Volumetrics of Killzone Shadow Fall](https://advances.realtimerendering.com/s2014/valient/Valient_Siggraph14_Killzone.pptx) | M. Valient | Guerrilla (Decima precursor) | SSR/volumetrics | Abstract + GDC 2014 deck |
| 73 | 2015 | [Towards Unified and Physically-Based Volumetric Lighting in Frostbite](https://advances.realtimerendering.com/s2015/Frostbite%20PB%20and%20unified%20volumetrics.pptx) | S. Hillaire | EA Frostbite | Volumetrics | Abstract + SlideShare copy |
| 74 | 2015 | [Stochastic Screen-Space Reflections](https://advances.realtimerendering.com/s2015/Stochastic%20Screen-Space%20Reflections.pptx) | T. Stachowiak | EA Frostbite | SSR | Read |
| 75 | 2015 | [The Real-time Volumetric Cloudscapes of Horizon: Zero Dawn](https://advances.realtimerendering.com/s2015/The%20Real-time%20Volumetric%20Cloudscapes%20of%20Horizon%20-%20Zero%20Dawn%20-%20ARTR.pdf) | A. Schneider | Guerrilla (Decima) | Clouds/sky | Read |
| 76 | 2015 | [A Novel Sampling Algorithm for Fast and Stable Real-Time Volume Rendering](https://advances.realtimerendering.com/s2015/siggraph15_volsampling.pptx) | H. Bowles, D. Zimmermann | Studio Gobo | Volumes/stability | Abstract |
| 77 | 2015 | [Sparkly but not too Sparkly!](https://advances.realtimerendering.com/s2015/siggraph15_sparkly.pptx) | H. Bowles, B. Wang | Studio Gobo | Stable procedural sparkle | Read |
| 78 | 2015 | [Multi-Scale Global Illumination in Quantum Break](https://advances.realtimerendering.com/s2015/SIGGRAPH_2015_Remedy_Notes.pdf) | A. Silvennoinen, V. Timonen | Remedy (Northlight) | GI/SSAO/SSR | Read |
| 79 | 2015 | [Rendering the Alternate History of The Order: 1886](https://advances.realtimerendering.com/s2015/rad_siggraph_advances_2015.pptx) | M. Pettineo | Ready at Dawn | MSAA/AA/post/shadows | Read |
| 80 | 2015 | [Learning from Failure (Dreams PS4)](https://advances.realtimerendering.com/s2015/AlexEvans_SIGGRAPH-2015-sml.pdf) | A. Evans | Media Molecule | SDF/point rendering | Read |
| 81 | 2015 | [Dynamic Occlusion with Signed Distance Fields](https://advances.realtimerendering.com/s2015/DynamicOcclusionWithSignedDistanceFields.pdf) | D. Wright | Epic (UE4) | DF AO/shadows | Read |
| 82 | 2015 | [GPU-Driven Rendering Pipelines](https://advances.realtimerendering.com/s2015/aaltonenhaar_siggraph2015_combined_final_footer_220dpi.pdf) | U. Haar, S. Aaltonen | Ubisoft (AC Unity) | Culling/prepass/VT | Read |


Topic tags are mine. Speakers are as credited on the course page; a name in parentheses is a co-author who did not present.

**Not covered in this window** (named in the brief or in the companion doc):
- Fox Engine / MGSV (GDC 2013).
- Need for Speed 2015 (various GDC talks).
- The Last of Us (Naughty Dog's 2016 page, which links from the 2016 index).
- Days Gone.
- Detroit: Become Human.
- Black Ops III (its talks are 2016 and later).

Frostbite's move to PBR ("Moving Frostbite to PBR", 2014) and Treyarch's "Getting More Physical" (2013) were given in SIGGRAPH's separate *Physically Based Shading* course, so they are referenced below only as context.

---

## 2. Phase by phase

### 2.1 Frame structure and engine architecture

**What the talks did.**
- **CryEngine 2 (2007) built its frame around an early depth pass.**
  - Mittring explains that Crytek chose an early-Z pass from the start because they expected heavy pixel shaders, and accepted the extra draw calls as the price [T19].
  - The depth was kept and reused everywhere: fog, soft particles, water shore fading, a full-screen "deferred" shadow-mask pass, motion blur, DOF, an edge-blur AA pass and SSAO [T19].
  - Mittring explicitly rejected full deferred shading for Crysis. He said it might suit the alien interiors, but in single-light outdoor scenes it "cannot play out its advantages" [T19].
- **Frostbite 1 (2007).** Andersson describes graph-based surface shaders and "instance shaders" (reusable sub-graphs) as the authoring model, with terrain materials built procedurally from height and slope masks [T17].
- **StarCraft II (2008)** is the first fully explained deferred pipeline in the course.
  - Depth, normals and colour components are written through MRTs during the main pass rather than in a separate G-buffer pass.
  - Only local lights are deferred. The sun stays forward-lit, because re-reading the G-buffer over the whole screen for one light would be slower [T24].
- **Destiny (2013):**
  - Tatarchuk frames the engine around multi-platform job threading: 6 hardware threads on 360, versus 2 threads plus 6 SPUs on PS3.
  - She sets a latency budget of about 70–90 ms of input-to-photon at 30 fps [T58].
- **Bungie/Umbra (2011)** reorganised Halo's world representation.
  - They moved from watertight shells with hand-placed portals to "polygon soup": voxelise, segment into regions, then derive connectivity automatically.
  - The stated reasons were artist pain, slow iteration and an indoor-only bias [T40].
- **AC Unity (2015) moved scene submission to the GPU** [T82]:
  - instance and cluster culling in compute;
  - 64-triangle clusters;
  - indirect multi-draw;
  - virtual texturing;
  - a 128k² virtual shadow map;
  - a "deferred texturing" path that stores UVs in the G-buffer.

**Trade-offs the authors named.**
- CryEngine 2: a depth prepass doubles draw calls, and more LODs can increase draw calls because they break instancing [T19].
- Destiny: the Xbox 360's 10 MB of EDRAM limited render-target size and so shaped the G-buffer choice [T58].
- AC Unity: triangle strips padded with degenerate triangles cost memory, and cluster order was non-deterministic [T82].

---

### 2.2 Visibility, culling and the depth prepass

- **CryEngine 2 (2007).** A full early-Z pass, later reused as a scene-depth texture. Where the hardware allowed, Crytek read the native Z buffer instead of writing a separate R16/R32 depth target, noting that a colour-less Z pass runs up to twice as fast [T19].
  - Its **LOD dissolve** was done *in the early-Z pass*: a screen-space dither texture and alpha test, followed by depth-equal shading.
  - Mittring adds that the dissolve is barely visible once the edge-blur post effect runs, and that started transitions were forced to finish quickly because objects mid-transition are slower to render [T19]. *(inference: this is an ancestor of the dithered LOD fades TI criticises when they rely on TAA. Crytek's version relied on a spatial edge blur and kept transitions short.)*
- **March of the Froblins (2008)** does crowd culling and LOD selection on the GPU [T22] (abstract only).
- **Battlefield 3 (2011)** describes a "z-buffer reverse-reload" trick for faster shadows. Hi-Z, re-filled by drawing in reverse, rejects shadow geometry quickly. It is very cheap on 360 and a bit more expensive on PS3 [T44].
- **Halo / Destiny visibility (2011)** replaced manual portals with automatic voxel-based cells and portals generated with Umbra [T40].
- **AC Unity (2015)** [T82]:
  - **Depth prepass with the best occluders only.** About 300 hand-picked "best occluders" are drawn at full resolution in about 0.6 ms (Xbox One/PS4 era). The result feeds the hardware Hi-Z/early-Z, is downsampled to 512×256 and merged with last frame's reprojected depth for GPU occlusion culling.
  - **Cluster depth sorting** gives a gain similar to a depth prepass, with no extra pass [T82].
  - **Static triangle backface culling** uses a precomputed per-cluster visibility mask (64 bits per cluster). It culled 10–30% of triangles in camera views and 30–80% in shadow views [T82].
- **Dynamic DF occlusion (2015)** culls object distance fields per tile before cone tracing [T81].

- **The Order: 1886 (2015)** used a full Forward+ prepass that also writes vertex normals and velocity, at **2.2–3.4 ms on PS4** [T79].

**How this compares with TI.**
- AC Unity's partial, occluder-only prepass at about 0.6 ms is the closest published match to TI's "partial prepass of big occluders". He sets a stricter 0.3 ms budget, but the logic is the same [T82].
- CryEngine 2's full early-Z is the opposite policy. TI's criticism of Crysis 3 writing normals and roughness in its prepass concerns a later evolution of this design ([companion §4](../RENDERING-PHILOSOPHY.md#4-depth-prepass--visibility)).

---

### 2.3 Geometry, LOD and tessellation

- **Progressive buffers (2006).** View-dependent LOD on static GPU buffers with per-vertex geomorph weights, so there are no pops or cracks.
  - Draw calls rise compared with purely hierarchical schemes.
  - The demo renders an 800k-triangle adaptive model at 30 fps from a 16M-triangle source [T1].
  - It also describes a naive frame-rate-driven LOD controller (raise LOD above 65 fps, drop it below 55) and explains that this reacts too late [T1].
- **Parallax occlusion mapping (2006)** traces a per-pixel ray against a height field, with soft self-shadowing. Its shader LOD blends to plain normal mapping at a distance [T5].
- **Tessellation:**
  - The Viva Piñata talk (2007) uses screen-space edge-length tessellation on the 360's diggable terrain, and disables tessellation for off-screen tiles [T15].
  - AMD's 2007 tessellation talk [T14] and Call of Duty: Ghosts (2014) [T71] used hardware tessellation for detail.
  - Ghosts kept tessellation within a 60 fps budget on PC and next-gen consoles; details are in the deck.
- **Ryse (2014) LOD selection** precomputes each mesh's geometric-mean triangle area. It switches LOD when the projected triangle size falls below a threshold, explicitly to cut both aliasing and cost from tiny triangles [T66]. *(inference: this is exactly TI's "quad overdraw, not triangle count" argument, stated by Crytek in 2014.)*
- **Avalanche (2012).** "Merge-instancing" draws many different small meshes in a single draw call on the 360 by doing vertex fetch in the vertex shader [T57].
- **Dreams (2015).** Evans surveys the abandoned renderers he tried before settling on CSG-evaluated SDFs rendered as dense point clouds in compute, "no triangles" [T80]:
  - SDF polygonisation was "surprisingly hard";
  - volumetric billboards cost too much fill-rate;
  - gigavoxels handled only single objects and used too much memory.

  It is a rare, frank record of the costs of non-triangle geometry.
- **AC Unity (2015)** splits meshes into 64-triangle clusters for GPU culling [T82]. This is a direct ancestor of the cluster-based culling later used by Nanite *(inference, based on chronology)*.

---

### 2.4 G-buffer, deferred vs forward, light culling

This is the area where the course shows the clearest arc, from forward rendering, through several deferred variants, to tiled and clustered methods.

**2007–2008: forward plus a depth pass, then partial deferral.**
- CryEngine 2 was forward with a depth pass [T19].
- StarCraft II deferred only its local lights [T24].

**2009: Light Pre-Pass / "deferred lighting"** (Engel) [T27].
1. Write a thin buffer of normals and specular power.
2. Accumulate lights into a light buffer.
3. Re-render the geometry and apply material terms.

Engel lists deferred shading's drawbacks as bandwidth, a full lighting equation re-evaluated per light, limited material variety and awkward MSAA. He argues the pre-pass makes MSAA easier and saves bandwidth. Among his light-rendering optimisations is **depth-fail stencil light volumes**, crediting Hargreaves and Valient (Killzone 2) [T27].

**2010: CryEngine 3's taxonomy** (Kaplanyan) [T34].

| Variant | G-buffer size |
|---|---|
| Classic deferred | 112–144 bits/pixel |
| Light pre-pass | about 96 bits |
| "Partial deferred lighting" (CE3) | 64 bits: depth 24 + stencil 8 + normal 24 + gloss 8 |

- Kaplanyan's stated costs: a thin G-buffer limits material variety, effectively to Phong.
- MSAA with deferred becomes supersampling.
- Transparency needs a "deep" G-buffer.
- He also introduces **best-fit normals**: a precomputed cube map lets 24-bit normals use far more of the available code space. Naive RGB8 normals use only about 2% of the values and band visibly [T34].
- The deck also covers texture-pipeline work: authoring sources at 16 bits per channel, colour-range renormalisation before DXT, linear-space textures on 360, and a custom 3Dc normal compressor [T34].

**2011: forward is still alive.**
- **Black Ops** stayed forward. Lazarov's speaker notes say deferred lighting was not suitable at 60 fps: too much constant overhead, extra passes or a fat G-buffer, poor MSAA and transparency support, and blending still too expensive [T45].
- **God of War 3** combined many lights per vertex on the SPUs into one "aggregate light", so the pixel shader evaluates a single light. With one light it is identical to per-pixel lighting [T47].

**2013: three G-buffer answers.**
- **Destiny** used a 96-bit G-buffer, which fits 1200×720 on 360 EDRAM without tiling [T58]:
  - 24-bit albedo;
  - a 2D-unwrapped normal;
  - an 8-bit material ID that indexes a **painted BRDF lookup texture**;
  - a specular-tint ID remapped from 18 to 8 bits.

  Tatarchuk compares it with Halo Reach's hybrid (forward for foliage and decorators, deferred elsewhere) and with light pre-pass. She notes pre-pass loses cheap decals, because no albedo buffer exists [T58].
- **Clustered shading** (Olsson; Persson for Avalanche) [T60].
  - Olsson argues tiled shading (2D tiles, "Forward+" in AMD's naming) suffers from depth discontinuities: one tile can intersect every light in the scene.
  - 3D clusters fix that, scale to very many lights, and work for forward, deferred, transparency and MSAA alike.
  - **Persson's part covered Avalanche's shipping variant** [T60]:
    - still a deferred engine, but with one unified light list used by forward passes for transparency;
    - 64×64-pixel tiles × 16 depth slices;
    - light assignment on the CPU, so it runs on DX10 hardware.

    His comparison slide says Forward+ "forces" a Z prepass and handles MSAA fine, but transparency needs another pass. He says tiled deferred inherits deferred's MSAA, memory and material problems. Avalanche's own history went: forward with world-space light tiles (Just Cause 2), then classic deferred with FXAA, then clustered.
- **REDengine 3** described moving from Witcher 2's DX9 deferred renderer to a DX11 Forward+ path for characters and hair [T61] (abstract only).

**2014: Insomniac's Light Linked List** [T69].
- A per-pixel linked list of lights is built at one-eighth resolution ("one eighth was the sweet spot").
- It uses about 7.25 MB at 900p or 10.15 MB at 1080p, which Bezrati says is 4 MB less than deferred lighting with R11G11B10.
- Its stated benefit is that particles and transparents receive lighting and shadows.

**2015: AC Unity's deferred texturing / MSAA trick** [T82].
- UV and tangent are stored instead of material data. Texturing is deferred to the lighting compute shader.
- Running the G-buffer at "2×MSAA" resolution cut G-buffer time from 3.03 ms to 2.06 ms (−32%) in their benchmark.

**How this compares with TI.**
- **Fox Engine's albedo-free lighting buffer, which TI praises, is the light pre-pass idea.** Lighting is accumulated without albedo, and albedo is applied at resolve, as in Engel's "Version B" [T27]. Engel credits stencil light volumes to Killzone 2 [T27].
- **Destiny's material-ID lookup** [T58] is the same pattern TI praises in Fox Engine's material IDs ([companion §6](../RENDERING-PHILOSOPHY.md#6-g-buffer-materials--texture-packing)).
- **Clustered and tiled lighting are where TI disagrees with the course.**
  - The course presents clustered shading as the robust future [T60].
  - TI measures clustered lighting as slower per lit pixel than stencil volumes ([companion §7](../RENDERING-PHILOSOPHY.md#7-deferred-lighting--brdfs)).
  - Olsson's argument is about predictability and scaling to thousands of small lights. TI's is about cost per pixel at typical light counts.
  - *(inference)* These measure different things, so the two positions are not directly contradictory.

---

### 2.5 Lighting, BRDFs and materials

**Valve Source (2006)** [T7].
- *Radiosity normal mapping*: lightmaps stored in a three-vector basis, so baked bounce light responds to normal maps, at three times the lightmap memory.
- An *ambient cube*, an irradiance-volume sample per model, gives characters directional ambient light alongside a few local lights.
- Specular via cube maps with Fresnel.
- An HDR section covering tonemapping.

**Halo 3 (2008)** [T20].
- SH lightmaps store incident radiance rather than exit colour.
- Diffuse and a Cook-Torrance-like specular are evaluated from the SH data.
- Chen notes SH lightmaps need much more storage than colour lightmaps, which required a custom compression scheme.

**Uncharted 2 characters (2010)** [T37].
- Hable lights skin with a single 12-tap blur standing in for the multi-Gaussian NVIDIA texture-space diffusion.
- He says a separate SSS pass was not worth the cost in gameplay, where the camera mostly sees the back of Drake's neck. It was reserved for close cutscenes.
- His notes argue for very detailed normal and diffuse maps softened by the lighting model rather than by blurry textures, and warn against baking AO into diffuse.
- He states that correct **linear-space lighting** matters more than everything else in the talk combined [T37].

**Black Ops physically based lighting (2011)** [T45]. This is the first production PBR talk in the course.
- **NDF:** normalised Blinn-Phong was chosen over Beckmann. They look nearly identical in the gloss range and cost about 6 versus 11 DX9 instructions.
- **Fresnel:** Schlick, using *l·h* for highlights. Lazarov argues that using the mirror-style *n·v* term for highlights looks worse than having no Fresnel at all.
- **Environment maps:** normalised by average diffuse irradiance at capture, then re-scaled per pixel from lightmap/lightgrid data.
- **Gloss-mip specular AA:** described under 2.10.
- **Diffuse stayed Lambert.**
- Constraints throughout are 60 fps: gamma 2.0, limited-range HDR (0–4), art-driven exposure, and a filmic curve baked into the colour LUT applied in LDR.

**Pre-integrated skin (2011)** [T48].
- Scattering is folded into a lookup indexed by N·L and curvature, so no blur pass is needed.
- Penner stresses that tonemapping matters for skin.

**Separable SSS (2012)** [T51].
- Two 1D passes replace the five-Gaussian sum, at about the cost of a bloom shader (abstract).

**Ryse (2014)** [T66].
- Moved CryEngine to physically based shading.
- Removed all constant and hemispherical ambient terms.
- Added **multiplicative "ambient lights"** so artists can shape bounce light and occlusion without breaking specular/diffuse balance.
- Admits microfacet models ignore multiple bounces.
- Remaps roughness in the visibility term after Burley, and compares against MERL measurements [T66].

**Destiny (2013).** Artists paint BRDF response curves into a lookup texture indexed by material ID, going deliberately "beyond physically based" when the art needs it [T58].

**How this compares with TI.**
- **Ryse and Oren–Nayar.** TI credits Ryse with Oren–Nayar diffuse ([companion §7](../RENDERING-PHILOSOPHY.md#7-deferred-lighting--brdfs)), but the Advances deck I read does not mention Oren–Nayar [T66]. It talks about roughness remapping and MERL comparisons instead. The Oren–Nayar claim most likely comes from Crytek's GDC 2014 Ryse talk *(inference; not verified here)*.
- **Lambert.** Black Ops kept Lambert [T45]. That fits TI's view that Lambert-diffuse PBR, which was the 2011–2014 consensus, is the root of the "plastic" look.

---

### 2.6 Shadows

**CryEngine 2 (2007)** [T19].
- A unified, cascaded sun shadow scheme.
- Noise-jittered PCF to soften edges.
- A **deferred shadow mask**: a full-screen pass reading early-Z depth writes per-light shadow terms into the channels of a screen texture, so shadow cost no longer scales with receiver draw calls.
- Trapezoidal shadow maps were tried and dropped.
- Mittring calls the noisy shadow edges a known trade-off.

**Bungie (2009)** [T25].
- Prefilterable soft shadows: exponential shadow maps and related moments methods.
- They discuss the precision demands, light-bleeding and "fattening" problems.

**Sample Distribution Shadow Maps (2010)** [T35].
- Cascade splits and bounds are computed from the frame's actual depth distribution.
- About 1 ms at 1080p for the reduction path on the tested GPUs.
- The histogram path is practical only on the ATI card tested.
- Lauritzen flags temporal instability of view-adaptive cascades as needing more work [T35].

**Adaptive volumetric shadow maps (2010).** Compressed transmittance functions per texel for hair and smoke [T36].

**Battlefield 3 (2011).** The z-buffer reverse-reload trick for cheaper shadow-map rendering on consoles [T44].

**CSM caching and scrolling (Insomniac, 2012)** [T53].
- Geometry that has not moved for a while, for example 5 seconds, is rendered into a cached map.
- Each frame the cache is scrolled laterally and in depth to follow the camera. Newly exposed slabs are filled, the map is copied, and only dynamic geometry is drawn on top.
- The cache is invalid when the camera FOV changes or "static" geometry moves.

**Ryse (2014)** [T66].
- The furthest cascades were replaced by an 8192² × 16-bit **static shadow map**: 128 MB, covering about 1.3 km² without resolution loss. Every object is drawn into it once.
- A full update takes about 10–15 ms on Xbox One, so it is time-sliced. It saves about 40–60% of shadow draw calls.
- Point lights are unwrapped into projectors in an importance-scaled atlas.
- A **dedicated character shadow map**, fitted to a tight bounding box, is max-blended into the shadow mask.
- Cutscenes use author-set near/far logarithmic splits at 2048², which "exceed screen resolution". SDSM was tried, but its GPU read-back caused artifacts [T66].
- The static map also shadows particles cheaply, with a 4×4 Gaussian via fetch4 [T66].

**Killzone Shadow Fall** (GDC 2014 companion deck, not the Advances talk).
- Shadow maps reached up to 60% of the lighting budget.
- Shadow proxies cut shadow triangles by 60–80% [companion source: [GDC 2014 deck](https://www.slideshare.net/slideshow/killzone-shadow-fall-gdc2014-valient-killzonegraphics/35308676)].

**Dynamic SDF shadows (2015)** [T81].
- Distance-field ray-traced shadows for the directional light.
- CSMs are kept where vertex animation matters, because SDFs only represent rigid meshes.
- Wright notes that billboard triangle LODs don't match the SDF.

**AC Unity (2015)** [T82].
- A 128k² virtual shadow map close to 1:1 shadow-to-screen density.
- Pages are identified from the depth buffer, and only visible pages are rendered.
- Last frame's shadow depth is reprojected for culling.

**How this compares with TI.**
- TI's favourite shadow optimisation, static caching (Black Ops III), descends directly from Insomniac's caching [T53] and Ryse's static map [T66].
- TI's "dedicated character shadow map" is Ryse's [T66].
- His "shadow density about screen density" rule echoes Ryse's 2048² cinematic splits that exceed screen resolution.
- His distance-field far shadows are Wright's [T81].
- Insomniac's design copies the cached map each frame [T53]. TI objects to copying high-resolution shadow maps (Callisto) but praises Black Ops III's compute restore. Both are copies, so *(inference)* his objection is to copy cost relative to resolution, not to caching itself.

---

### 2.7 Global illumination and sky

**Baked and precomputed**
- **Valve's radiosity normal maps and ambient cube** (2006) [T7].
- **Halo 3 SH lightmaps** (2008) [T20].
- **Bungie (2009):** GPU precomputation of GI and a CIE sky in SH [T25].
- **Enlighten in Frostbite (2010)** [T32].
  - Precomputed visibility with CPU runtime relighting, so lights and time of day can change while geometry stays static.
  - Convergence takes about 4 frames, roughly 66 ms of lag at 60 fps, which they say is not visible in practice.
  - The DICE motivation was fast iteration compared with slow lightmap bakes.
- **Black Ops (2011):** lightmaps plus a light grid plus environment probes, all baked offline by ray tracing. Lazarov calls baking a guarantee of constant performance [T45].
- **Quantum Break (2015)** [T78].
  - Voxel cone tracing and VPLs were tried and rejected as too expensive for the quality wanted.
  - They shipped precomputed irradiance volumes with extra precomputed transport, so lighting changes still propagate.
  - A sparse voxel tree also stores **reflection-probe visibility**, used to choose which probe a reflection should use.
  - Screen-space diffuse, AO and reflections fill in small-scale detail.
  - Specular PRT was judged too data-heavy [T78].

**Fully dynamic**
- **Evans (2006).** Approximate GI and AO for dynamic scenes, stylised rather than physically exact [T9].
- **Light Propagation Volumes (2009)** [T26].
  - Reflective shadow maps inject virtual point lights into an SH grid, which is then propagated.
  - The budget was 10% of a 30 fps console frame, about 3.3 ms. Massive point-light injection ran at about 2 ms on 360/PS3.
  - Kaplanyan acknowledges light bleeding through thin objects and flicker from the RSM's limited resolution, addressed with texel snapping and filtering.
- **Dust 514 (2012).** Height-field impostor layers are cone-traced for first-bounce GI and glossy reflections on PS3: about 1.5 ms indirect and 2.0 ms reflections at 720p, plus a 2 ms light-cache budget. Dynamic objects are the main limitation [T50].
- **UE4 Elemental (2012).** Sparse voxel octree cone tracing ("SVOGI", after Crassin 2011) was the demo's headline [T54].
  - **Demo setup:** a GTX 680, Direct3D 11, 30 fps, FXAA, rendered at 90% of 1080p with "no preprocessing".
  - **How it worked:** diffuse uses 9 interleaved world-space cones plus a 5×5 recombine filter; specular uses one cone whose angle comes from specular power.
  - **Mittring's own list of challenges:** leaking through thin walls, wide cones that show artifacts while narrow ones are slow, direction-dependent mips, voxelising triangle meshes, and memory management.
  - Epic dropped it from shipping UE4 *(external fact, not from the deck)*.
- **LBP2 voxels (2011).** PS3 dynamic voxelisation for lighting and effects [T43].

**Sky, atmosphere and clouds**
- **Parthenon (2006):** a time-lapse HDR sky drives the lighting [T2].
- **Wenzel (2006):** Crysis-era atmospheric scattering and volumetric fog [T6].
- **Horizon: Zero Dawn clouds (2015)** [T75].
  - Raymarched Perlin–Worley and curl noise.
  - The naive approach cost about **20 ms**. The shipped target was about **2 ms** and 20 MB, reached by rendering a quarter-resolution buffer and updating 1 in 16 pixels per frame, reprojecting the previous frame elsewhere.

**How this compares with TI.**
- **Agreement.** TI's "bake hints, relight dynamically" philosophy matches Enlighten [T32], Halo 3 [T20], Black Ops [T45] and Quantum Break [T78], which he names as a reference.
- **Disagreement.** He rejects reflective shadow maps [T26] and per-frame voxel GI [T54].
- **Clouds.** The Horizon clouds keep their own reprojection inside their own buffer. That is the "every effect owns its temporal stability" pattern TI asks for, not frame-wide TAA [T75].

---

### 2.8 Ambient occlusion

**CryEngine 2 introduced SSAO (2007)** [T19].
- The idea came from reusing the depth already in a texture.
- Samples are taken in a sphere, varied per pixel by reflecting them through a random plane read from a small texture.
- Mittring says it works best applied to ambient lighting only, because applying it to direct lighting moved the look away from realism.

**StarCraft II (2008)** published the next refinement [T24].
- 8–32 samples.
- An artist-shaped occlusion falloff.
- A normal-oriented hemisphere to stop self-occlusion.
- A screen-space sampling-radius limiter for close-ups.
- A depth- and normal-aware Gaussian blur.
- A note that AO is low-frequency, so its depth input can be reduced in resolution.
- Artists quickly used it as fake GI, which demanded more samples and a wider radius [T24].

**Toy Story 3 (2010)** [T31].
- SSAO via **line integrals**: each 2D sample measures the occluded fraction of a sphere's volume, an idea credited to Peter-Pike Sloan. Extra "faked" samples produce noise, which is cleaned with an edge-aware blur.
- All lighting was dynamic. Ambient light came from SH "irradiance light rigs" recomputed live, so artists could tweak them, which the speakers say improved the ambient look immediately.

**Battlefield 3 (2011)** [T44].
- HBAO on high-end PC. On consoles and mid-range PC, a line-sampled volumetric-obscurance SSAO at half resolution, about **one third the cost of HBAO**, "pretty stable" with almost no false occlusion.
- They deliberately **skipped the bilateral upsample**, which costs about 2.0–2.5 ms on console. The authors say the halos aren't very noticeable in an action game with subtle AO.
- The 9×9 blur was accelerated by aliasing the 8-bit AO texture as ARGB8: 0.1 ms on PS3 and 0.18 ms on 360 at 640×360.

**Vicarious Visions (2012).** Scalable AO derived from volumetric obscurance and McGuire's work, using the depth-mip trick on DX11. For forward renderers, normals are derived from depth [T49].

**UE4 Elemental (2012)** [T54].
- SSAO is angle-based "similar to HBAO" and uses the G-buffer normal: 6 sample pairs into a half-res Z buffer, with 16 rotations in a 4×4 interleave.
- A 5-tap normal- and depth-weighted "G-buffer blur" removes the AO dither. The same pass reduces specular aliasing with a Toksvig-style specular-power reduction.

**Ryse (2014)** [T66].
- SSAO was replaced by **screen-space directional occlusion**: an SH-like constant term applied to indirect light, and a directional term that gives contact shadows for direct light.
- A top-down height-map **large-scale AO**: 0.5 m per pixel, 2048² for 1 km², a 7.5 m radius, 4 interleaved samples, about **0.4 ms on Xbox One**. It breaks where the height map misrepresents overhangs.

**Quantum Break (2015)** [T78].
- Line-sweep, horizon-based AO: **1.4 ms at 720p on Xbox One**, accumulated temporally (4×36 directions over frames).
- Screen-space diffuse at 0.45 ms.

**Dynamic DF AO (2015)** [T81].
- Cone-traced object SDFs plus a global heightfield.
- **3.7 ms on PS4** (a breakdown on a Radeon 7870 at 1080p sums to 3.44 ms).
- Half-resolution filtering and 4-frame temporal supersampling reuse TAA's velocities.
- Wright acknowledges **stale occlusion behind moving objects** caused by the temporal filter, worst-case updates of about 7 ms on teleport, and over-occlusion from small features near the cone axis.

**How this compares with TI.**
- **SSAO's original sins.** TI's checklist (halos, noise, missing normals, applying AO to direct light) reads like a list of these early talks' declared compromises:
  - BF3 *chose* halos to save 2+ ms [T44].
  - Mittring *restricted* AO to ambient [T19], which agrees with TI's "AO shouldn't apply in direct light".
  - StarCraft II *added* normals to fix self-occlusion [T24].
- **SSDO.** TI rejects SSDO (Crysis 3, KCD2). Ryse's directional occlusion is the same family [T66].
- **Temporal dependence.** DFAO's reliance on temporal reuse [T81] is the kind of effect TI says should carry its own temporal filter. Wright's filter *is* separate, but it reads TAA's velocity buffer.

---

### 2.9 Reflections

- **ToyShop (2006):** planar and environment reflections plus rain effects in a demo setting [T3].
- **Black Ops (2011):** roughness-prefiltered, irradiance-normalised probes, with a fitted environment BRDF term [T45].
- **Dust 514 (2012):** height-field cone traces give glossy reflections on PS3 for about 2 ms at 720p. Vertical surfaces and dynamic objects are unsupported [T50].
- **Thief (2014)** [T70].
  - A tiered system: SSR, then image-based reflection proxies, then local cube maps, then a global cube map.
  - The goal was under 5 ms on PS4/XB1/PC.
  - IBR proxies cost 8–10 ms at 1080p before optimisation (about 50 per frame), so they went to half resolution.
  - SSR worst case was about 1–1.5 ms full screen, under a "quasi-horizontal reflector" assumption that the authors call empirical.
- **Killzone Shadow Fall (2014)** [T72]. Only the abstract was readable; details are from the GDC 2014 companion deck.
  - Half-resolution SSR, each frame tracing one pixel of every 2×2 quad, so full resolution is covered over 4 frames.
  - A screen-space XY march with roughness-dependent step size.
  - Hit colour is reprojected from the previous frame, which allows multi-bounce.
  - A BRDF-matched mip chain and a temporal filter with a neighbourhood colour-range test.
  - On a miss it falls back to localised static cube-map zones, then a background cube map.
  - Acknowledged: the mip filtering is not depth-aware.
- **Stochastic SSR (Frostbite, 2015)** [T74].
  - 1/8-resolution tile classification sets a per-tile ray budget.
  - Low-roughness pixels get exact hierarchical-Z tracing; rough pixels get a cheap linear march.
  - GGX importance sampling uses a Halton sequence, with a 0.7 bias towards the mirror direction. A matching filter bias picks pre-filtered mips by cone footprint.
  - **Ray reuse:** neighbouring pixels share hits, weighted by each pixel's BRDF over the original PDF and renormalised.
  - Its own temporal pass reprojects using the *reflected* depth to avoid parallax smear, with neighbourhood clamping.
  - **PS4 timings** (Frostbite testbed, 1600×900, all pixels reflective, all passes async compute):

    | Configuration | Total | Of which temporal pass |
    |---|---|---|
    | 1 ray per half-res pixel, 4 resolve samples | 2.19 ms | 0.30 ms |
    | 2 rays, 4 resolve samples | 3.34 ms | — |
    | 4 rays, 1 resolve sample | 4.41 ms | — |

  - **Acknowledged:** tiny bright highlights stay noisy (adaptive sampling is future work), and the clamp trades some reflections for less noise.
  - **Reliance on frame TAA.** A bonus slide explains that the 2×2 ray-reuse pattern produces noise that "makes Temporal AA unhappy". The fix spreads the four jointly resolved pixels wider than TAA's 3×3 window and changes them every frame, so the frame-wide TAA "resolve[s] that to a smooth hi-resolution image" [T74].
- **Quantum Break (2015):** SSR at 0.5 ms and reflection occlusion at 0.8 ms (720p, XB1), with probes chosen by voxel visibility [T78].

**How this compares with TI.**
- TI holds up Frostbite's SSR as the reference and says it "works without TAA" at about 0.8 ms in NFS 2015.
- The 2015 talk shows the algorithm has its **own** temporal pass. It also deliberately leans on frame-wide TAA to hide its ray-reuse pattern, and costs 2.2–4.4 ms on PS4 with every pixel reflective [T74].
- The two accounts can both be true if NFS shipped a cheaper or reconfigured variant *(inference)*. But the original design is not TAA-independent.

---

### 2.10 Anti-aliasing and temporal techniques

This is the most consequential thread in the course for TI's argument. Read in order, the talks show the industry moving from post-process AA, through MSAA combined with temporal blending, to multi-frame accumulation.

**Before 2011.**
- **CryEngine 2 (2007)** used a depth-aware **edge-blur post pass** ("EdgeAA") [T19].
- **AMD (2009)** presented MSAA-sample-aware **custom resolve filters**: edge-detect directional resolve, shipped as a Radeon driver mode [T29].
- **Black Rock (2009)** described G-buffer MSAA edge detection with centroid sampling, and a screen-space alpha-mask technique for Pure's foliage after noting the limits of alpha-to-coverage [T28].
- **Light pre-pass (2009)** argued its structure eased MSAA on DX10.1, 360 and PS3 [T27].
- **Kaplanyan (2010)** stated that MSAA with deferred amounts to supersampling bandwidth [T34].

**2011: "the year of post AA".** No Advances talk covered it directly, but Sousa's 2013 deck recalls it.
- FXAA, MLAA, SMAA, DLAA and analytic methods all appeared that year.
- SMAA 2TX / 4x was presented as MSAA + morphological + a **2-subpixel-buffer temporal** step with velocity-length weighting [T63].

**2012.**
- **UE4's Elemental demo** still shipped with **FXAA**, at 90% screen percentage [T54]. Temporal AA arrived with the 2013 Infiltrator demo, according to Karis [T65].
- **Persson** presented two techniques [T57]:
  - **phone-wire AA**: wires are clamped to at least a pixel wide and faded, so they never go sub-pixel;
  - **second-depth AA**: an analytic edge AA using a second-depth buffer.
- **Rock-Solid Shading** made specular aliasing a first-class problem [T55]:
  - Toksvig gloss adjustment baked into gloss maps, so there is no runtime cost;
  - LEAN mapping, more accurate but needing two textures, high precision and a tangent frame in a deferred G-buffer.

  Hill notes the art team had simply come to accept temporal aliasing [T55].
- **Lazarov (2011)** had already baked normal variance into gloss maps. It fixed "distant surfaces behaving like giant mirrors" and, as a side effect, anti-aliased specular [T45].
- **Dust 514** rendered at 1280×720 and upscaled to 1080p with **sub-pixel jitter and temporal accumulation**, using a neighbourhood test against the low-resolution image to reject history [T50].
  - The upscale costs 3 ms but replaces 1.4 ms of FXAA, a net 1.6 ms on PS3.
  - Karis later cites this talk as a source of neighbourhood clamping [T65].

**2013: SMAA 1TX (Sousa)** [T63].
- Sousa first covers practical **deferred MSAA**:
  - a custom per-sample mask instead of SV_Coverage;
  - stencil-batched sample-frequency passes;
  - alpha-test supersampling;
  - shortcuts such as pixel-frequency shadows and max-depth for soft particles.

  He warns that deferred MSAA "breaks regularly" as features are added without MSAA in mind, and that it should be designed in up front.
- **SMAA 1TX** then replaces the 2-buffer temporal step with an **accumulation buffer "alike TXAA"**:
  - history is clamped to the current neighbourhood's colour extents (citing Malan 2012);
  - the blend weight depends on local frequency, to keep sharpness;
  - the stated cost is "4 extra texture ops and a couple of ALU".

  The stated motivation was robustness: 2-frame velocity-weighted TAA cannot handle signal changes, transparency or missing velocities [T63].

**2014: three different answers.**
- **Karis, UE4 temporal supersampling** [T65]. What he argues:
  - **MSAA** is too expensive with deferred and does nothing for shading aliasing.
  - **Spatial post-AA** can't see sub-pixel features and isn't temporally stable.
  - **Specular lobe filtering** (Toksvig/LEAN) should be used when possible, but can't prefilter geometry or procedural texturing.

  How it works:
  - **Jitter and history:** Halton(2,3) jitter, 8–16 samples in practice, and an *exponential moving average* history ("nearly infinite" samples in fixed storage).
  - **Resolve filter:** a Blackman–Harris filter about 2 pixels wide.
  - **History rejection:** velocity dilated to the nearest of 5 samples; ghosting handled by **YCoCg neighbourhood clipping** rather than depth or velocity weighting; a "responsive AA" stencil flag for small particles.
  - **Anti-flicker:** the blend factor is reduced near clamp events.
  - **Mip bias:** "Mipmap bias all textures" to fight blur.
  - **Noise filter:** the same filter is also a "noise filter" for SSR and SSAO, "doesn't cost anything extra".

  Acknowledged limits:
  - translucency is "a poor fit";
  - TAA is a "firewall": anything after it jitters, and spatial filters before it flicker;
  - flicker is "not completely solved";
  - reprojection blurs;
  - it "needs a lot of perceptual tuning".

  Its stated conclusion: production-ready, high quality, high performance [T65].
- **Ryse** chose SMAA 1TX because MSAA wasn't an option on Xbox One with deferred (bandwidth and ESRAM size), and 2× MSAA wasn't enough quality anyway [T66]. Specular aliasing was handled at source, as follows.
  - Roughness is stored with the normal map, then split into BC5 + BC4.
  - Normal variance is baked into roughness (Toksvig).
  - A screen-space normal-variance filter handles G-buffer edits such as decals and wetness [T66].
- **Drobot, Hybrid Reconstruction AA (Ubisoft)** [T67].
  - **Coverage reconstruction:** uses GCN's EQAA/FMask coverage samples to reconstruct edges after lighting at one shaded sample per pixel ("CRAA").
  - **Temporal:** a FLIPQUAD 2-sample pattern made effectively 4× over two frames.
  - It explicitly **criticises exponential history buffers**: no sample can be removed, so finite jitter patterns never converge and high-contrast detail "fizzes".
  - Its alternative is an extension of Killzone Shadow Fall's approach: **only two unique frames** are super-sampled, with motion- and colour-flow constraints.
  - Undecided ending: Drobot says that with perfect LODs they would ship CRAA; otherwise SMAA + analytic AA on alpha test.
- **Killzone Shadow Fall** (companion GDC 2014 deck, not the Advances talk).
  - It shipped temporal reprojection + FXAA, with about **16 frames** of history and colour-similarity blending, after a late MSAA plan fell through.
  - Multiplayer rendered 960×1080 interleaved columns, reprojected to 1080p60.
  - Valient lists reprojection blur, normally hidden by MSAA, as a problem [[GDC 2014 deck](https://www.slideshare.net/slideshow/killzone-shadow-fall-gdc2014-valient-killzonegraphics/35308676)].

**2015.**
- **The Order: 1886** [T79]. Forward+ with EQAA 2f/4x, a 2-pixel cubic custom resolve, and an un-jittered exponential-history TAA. The AA costs about 2.5 ms on PS4. Details are in 2.15.
- **Bowles** presented two talks that both treat stability as a sampling-design problem rather than a TAA problem.
  - **"Sparkly but not too sparkly"** makes a procedural sparkle effect stable by construction [T77].
  - **Structured volume sampling** fixes sample positions in world space so that raymarch samples don't swim under camera motion [T76].

**How this compares with TI** (detailed in section 4).
- TI's "two frames only, no accumulation buffer" position is exactly Drobot's 2014 argument [T67], and SMAA 2TX's design [T63].
- The 2013 SMAA 1TX deck shows Sousa himself moving *towards* an accumulation buffer [T63]. TI's reference "Crysis 3 SMAA T2x" is the earlier, two-buffer mode.
- TI's "specular AA at the source" is Lazarov [T45], Hill and Baker [T55], and Ryse [T66].

---

### 2.11 Transparency, particles and VFX

- **GPU particles (2007).** Non-parametric GPU particles with collisions against volume textures and force splatting [T10].
- **OIT with D3D11 per-pixel linked lists (2010)**, then **pixel synchronisation (2013)**, which gives ordered programmable blending, single-pass depth peeling and deep shadow maps with bounded memory [T33] [T59].
- **AVSM (2010):** shadowing for smoke and hair [T36].
- **Particle trimming (2012).** An automatic tool fits a 4–8-vertex polygon to each sprite's alpha.
  - Persson's examples cover roughly 60% to 52% of the original quad area.
  - Their cloud atlas ran more than twice as fast [T57].
- **Destiny (2013):** transparent lighting and particle optimisations as named sections [T58].
- **Ryse (2014)** [T66].
  - Particles were made physically consistent: environment probes replaced constant ambient, and all particles receive shadows.
  - Light is accumulated per vertex or per tessellation control point (after Persson). Ryse notes this is still slow because of the tessellation overhead.
- **Light Linked List (2014):** the main point is lighting and shadowing of transparents [T69].
- **Wronski's volumetric fog (2014)** [T68].
  - A frustum-aligned 3D texture, 160×90×64 or ×128.
  - About **1.1 ms** total, 1.6 ms at double resolution. Density and lighting is the largest part at about 0.43 ms.
  - Applied with one 3D-texture fetch, so it composites with any number of transparent layers.
  - Low-pass filtering of shadow input was used to fight flicker.
  - Temporal jitter and reprojection were listed as next steps.
- **Frostbite unified volumetrics (2015)** [T73]. Facts are via the SlideShare copy, because the 154 MB PPTX wasn't fetched.
  - Froxels on 8×8 tiles with 64 slices, aligned to Frostbite's light tiles.
  - Halton jitter with about 5% exponential blending of history.
  - Energy-conserving integration.
  - **PS4 at 900p:** about 2.95 ms at 8×8 tiles, 0.83 ms at 16×16.
  - **Acknowledged:** trails from animated materials and moving lights, and a suggestion that neighbourhood clamping might help.
- **KZ:SF volumetrics** (via the GDC companion deck): a half-resolution raymarch with a random offset, a bilateral blur to remove the dither, and blending with the previous frame weighted by similarity.

**How this compares with TI.**
- TI's "tight cutout geometry" for VFX is Persson's particle trimming [T57].
- His dislike of IGN-noised volumetric fog targets the jitter-and-accumulate design that Frostbite's 2015 talk made standard [T73]. Its authors list trails and ghosting as open problems.

---

### 2.12 Post-processing: tonemapping, motion blur, DOF, bloom

**Tonemapping**
- **Black Ops** applied a filmic curve inside the final colour LUT, in LDR, for speed [T45].
- **Hable's 2010 deck** pushes linear lighting and avoiding black-crushed textures. The well-known Hable filmic curve is from his GDC 2010 talk, not this one [T37].
- **Penner** stresses tonemapping for skin [T48].
- **Karis** blends TAA history with luminance weighting to avoid HDR fireflies, rather than tonemapping before accumulation [T65].

**Depth of field**
- StarCraft II [T24].
- **BF3 bokeh** (2011): a DX9 scatter-gather approach at 640×360 [T44].
- **Sousa (2013)** [T63].
  - Physically parameterised CoC (f-stops, focal length).
  - A separable, flexible-kernel bokeh: 49 + 9 taps in **0.52 ms at 1080p on an HD 7970**.
  - Scatter approaches were dismissed as costing over 5 ms in bad cases.
- **AW (2014):** half-resolution scatter-as-gather DOF with tile min/max CoC. Translucency DOF is acknowledged as unsolved [T64] (via Jimenez's blog post on the talk).

**Motion blur**
- **Vicarious Visions (2012)** [T49].
  - Adapted McGuire's reconstruction filter: **tile max velocity** with N×N tiles (N = maximum blur), a 3×3 neighbourhood max, then sampling along the dilated velocity.
  - The authors themselves **alternate samples between centre and neighbourhood velocity to avoid tile-boundary artifacts**.
- **Sousa (2013)** [T63].
  - Combined McGuire's tile-max and neighbour-max with his own 2008 **separable two-pass** blur: 6 + 6 taps, 0.47 ms at 1080p on a 7970.
  - Object velocity is written in the G-buffer only when needed, so no separate geometry pass.
- **AW (2014):** scatter-as-gather MB with explicit transparency handling. Camera-rotation blur was removed. The noise for its shadow filtering was the new **interleaved gradient noise** [T64].

**Bloom and exposure**
- **UE4 Elemental (2012)** [T54].
  - Bloom was built **explicitly on Kawase (2004)**: blur while downsampling 5 times, then blur while upsampling and summing, with a lens-dirt texture.
  - Image-based lens flares.
  - A 64-bucket compute histogram for eye adaptation that ignores the darkest 90% and brightest 2%.
- **AW's pyramidal bloom** (2014) [T64].
  - No threshold.
  - Mips are blended at a low weight.
  - Fireflies are suppressed with a 1/(1+luma) weighting in the downsample.
  - A 3×3 tent upsample.

**Other post**
- **Cars 2 (2011)** moved post to the PS3's SPUs, including stereo at no GPU cost [T41].
- **BF3 (2011)** used chroma subsampling for full-screen effects [T44].

**How this compares with TI.**
- **Motion blur.** TI's "separable pass (CryEngine 2008)" is Sousa's [T63]. His "avoid tiled max-velocity blur" targets the McGuire tile structure that Vicarious Visions [T49] and Sousa [T63] adopted, though both mitigated the tile edges.
- **IGN.** TI's "never IGN" rule targets Jimenez's 2014 noise [T64]. Jimenez paired it with a spiral pattern *specifically* for temporal stability in an 8-tap shadow filter.
- **Bloom.** UE4's original 2012 bloom was itself a Kawase-derived down/up chain [T54]. TI praises Kawase bloom (MGSV) while criticising UE, so *(inference)* his complaint is with later UE bloom defaults, not with UE4's starting point. Jimenez's 2014 pyramid [T64] is the same family with a different kernel.

---

### 2.13 Tools, workflow and production

- **Frostbite (2007):** graph-based shader authoring and procedural terrain masks [T17].
- **Polygon soup (2011):** removing manual portals was justified entirely by artist iteration speed [T40].
- **Enlighten (2010):** chosen for fast iteration compared with lightmap bake times [T32].
- **Black Ops (2011):** PBR adopted partly to simplify authoring, removing per-material Fresnel and environment-map tweaks. The conclusion warns it is a "package deal" that needs engineering and art effort together [T45].
- **CryEngine 3 (2010):** a texture pipeline from 16-bit sources [T34].
- **Destiny (2013):** BRDF lookup tables painted by artists [T58].
- **Particle trimming (2012):** automatic hull fitting turned a tedious manual task into a tool [T57].
- **Ryse (2014):** designers control static-shadow-map placement and updates. Exposed cutscene shadow splits replaced automatic SDSM [T66].
- **Thief (2014):** reflection-system art-pipeline costs are part of the talk [T70].
- **KZ:SF** (GDC companion): lightmap bake times of days, and late adoption of light probes, listed as a mistake.

**How this compares with TI.** These talks are early evidence for his "workflow is the real bottleneck" theme ([companion §17](../RENDERING-PHILOSOPHY.md#17-ui-cpu--workflow)).

---

### 2.14 Hardware-specific parallelism

The PS3-era talks are largely about moving work off the GPU:
- God of War 3 lighting on SPUs [T47];
- Cars 2 post on SPUs [T41];
- LBP2 voxelisation [T43];
- Destiny's job system [T58].

The 2014–2015 talks move the same ideas to GCN compute:
- AC Unity GPU-driven culling [T82];
- the HRAA coverage tricks [T67];
- SSR and AO async compute [T74] [T81].

---

### 2.15 Case study: The Order: 1886 (2015), the course's MSAA-era shipping game

Pettineo's talk [T79] is the most complete account in the course of a shipped PS4 game that kept MSAA. Because TI often holds "MSAA + temporal" up as the alternative to Unreal-style TAA, its details are worth reading closely.

**Renderer: Forward+** [T79].
- **Depth prepass:** writes vertex normal and velocity as well as depth.
- **Light culling:** per-tile light lists culled against depth on async compute, plus a separate transparent list.
- **Shaders:** compiler-generated per-material pixel shaders.

**GPU budget per pass on PS4** [T79]:

| Pass | ms |
|---|---|
| Prepass | 2.2–3.4 |
| Shadows | 2.3–5.1 |
| Opaques | 6.7–9.0 |
| Transparents | 1.5–9.5 (hair in close-up cutscenes) |
| Full-screen effects | 3.0–3.5 |

**AA recipe** [T79]:
- **EQAA** with 2 colour fragments and 4 coverage samples.
- **Compute-shader custom resolve:** a cubic filter exactly two pixels wide, with no negative lobes because those ring with HDR. Samples are weighted by 1/(1+luminance), corrected for exposure, to tame HDR highlights.
- **Temporal AA:** an exponential moving average reprojected with velocity and clamped to the neighbourhood min/max computed during the resolve. There was **no jitter**, which Pettineo says there was no time to integrate.
- **Optional unsharp-mask sharpening** afterwards.
- **MSAA-aware intermediate passes:** deferred decals, low-res transparents and AO upsampled per depth subsample, alpha test per subsample or A2C, and DOF using the minimum CoC across samples.

**AA cost.** The shipped configuration cost about **2.5 ms** in the measured scene: the frame went from 15.7 ms with no AA to 18.2 ms. Colour and depth memory roughly doubles at 2 fragments, and quadruples at 4×4 [T79].

**Trade-offs Pettineo states himself.**
- The wide filter deliberately **trades detail for stability** and gives a "soft" look.
- He says this suited the game's film style but is "definitely not for everybody" and has gameplay implications [T79].

**Shadows** [T79]:
- 16 spot casters plus 4 cascades, all EVSM, with a 4×MSAA depth render to double effective resolution;
- **cached spotlight shadows** that only regenerate when something moves;
- **precomputed shadow-caster visibility** built at level-build time;
- SDSM-style cascade fitting with one frame of read-back lag.

He admits these problems:
- 16-bit EVSM leaks and has precision problems;
- prefiltering costs about 0.5 ms per 1024² map;
- the "time-warp" trick for SDSM lag "wasn't stable".

**How this compares with TI.**
- The Order matches TI on MSAA, on specular prefiltering (Pettineo: "you should definitely do this"), and on cached shadows.
- It **contradicts** TI on four other points:
  - a full prepass of 2.2–3.4 ms that also writes normals and velocity;
  - a deliberately **wide** two-pixel resolve;
  - an **exponential-history** TAA;
  - post-sharpening.

  *(inference)* The course's flagship "MSAA game" is therefore closer to the Karis model of image quality than to TI's.


---

## 3. How the consensus moved, 2006–2015

The headings below describe trends. Each claim rests on the talks linked; the overall "story" is my synthesis *(inference)*.

### 3.1 Forward → partial deferred → deferred variants → tiled/clustered → GPU-driven

| Period | Typical architecture | Evidence |
|---|---|---|
| 2006–07 | Forward with baked lighting. CryEngine 2 adds an early-Z pass reused for screen-space tricks | Valve [T7], CryEngine 2 [T19] |
| 2008–10 | Partial deferral: deferred local lights (StarCraft II), light pre-pass (Engel), CE3's 64-bit "partial deferred lighting" | [T24] [T27] [T34] |
| 2011 | A split. Many 60 fps titles stay forward and argue deferred can't hit 60 (Black Ops). PS3 titles push lighting to SPUs (God of War 3) | [T45] [T47] |
| 2013 | Fat-but-compressed G-buffers with material IDs (Destiny). Clustered shading proposed as the unified answer for forward and deferred (Avalanche). Forward+ for characters (REDengine 3) | [T58] [T60] [T61] |
| 2014–15 | Compute-heavy current-gen pipelines: per-pixel light lists (Insomniac LLL), GPU-driven culling, cluster rendering and deferred texturing (AC Unity) | [T69] [T82] |

The reasons given shifted over time.
- **2009–10:** bandwidth and G-buffer size, on 360 EDRAM and PS3 [T27] [T34] [T58].
- **2011:** latency and 60 fps overhead [T45].
- **2013:** robustness with many lights, transparency and MSAA [T60].
- **2015:** CPU draw-call cost and scene complexity [T82].

### 3.2 Anti-aliasing: MSAA → post-AA → hybrid (MSAA + SMAA + 2-frame temporal) → accumulation TAA

1. **2007–2009.** Hardware MSAA where affordable, plus custom resolves and edge blurs.
   - CryEngine 2's edge blur [T19].
   - AMD's custom resolve [T29].
   - Black Rock's MSAA edge detection [T28].
   - The light pre-pass was sold partly on easier MSAA [T27].
2. **2010–2011.** Deferred makes MSAA costly [T34]. Post-AA (FXAA, MLAA, SMAA) fills the gap, and in Crytek's line SMAA is combined with 2× MSAA and a **2-frame** temporal step (SMAA 2TX/4x) [T63].
3. **2012.** Shading aliasing becomes a named problem.
   - Specular AA by gloss or variance prefiltering [T45] [T55].
   - Analytic edge AA (GBAA, second-depth AA) [T57].
   - The first neighbourhood-clamped temporal accumulation, used for 720p→1080p upscaling on PS3 (Dust 514) [T50].
4. **2013.** Sousa shows practical deferred MSAA but moves SMAA's temporal part from 2 frames to an **accumulation buffer with neighbourhood clamping** (SMAA 1TX) [T63].
5. **2014: the field splits.**
   - **Epic** adopts pure temporal supersampling, rejecting MSAA, rejecting spatial AA, and using an exponential history [T65].
   - **Crytek's Ryse** uses SMAA 1TX because Xbox One ESRAM ruled out MSAA [T66].
   - **Ubisoft's Drobot** argues *against* exponential history and for **two unique frames plus coverage-based reconstruction** [T67].
   - **Guerrilla's KZ:SF** ships a 16-frame history plus FXAA, and interlaced reprojection in multiplayer (GDC companion).
6. **2015.** Temporal accumulation is assumed infrastructure. Other effects are now built on top of it:
   - SSR leans on frame TAA to resolve its noise [T74];
   - volumetrics jitter and accumulate [T73];
   - DF AO reuses TAA's velocities [T81].

   **The Order: 1886** is the MSAA holdout: Forward+ with EQAA 2f/4x. But it pairs MSAA with a deliberately wide resolve and an exponential-history TAA, and it cites SMAA 1TX, Dust 514 and KZ:SF as its inspirations [T79].

**In short:** between 2013 and 2015, temporal accumulation went from being one component of AA to being the denoiser other effects were designed around. That is the shift TI objects to ([companion §1](../RENDERING-PHILOSOPHY.md#1-core-philosophy), [§14](../RENDERING-PHILOSOPHY.md#14-temporal-dependency--noise-patterns)).

### 3.3 Physically based shading

- **2008–2010: physically *motivated*.**
  - SH lighting with Cook-Torrance-like specular in Halo 3 [T20].
  - Normalised Phong in CE3's G-buffer [T34].
  - Hable's insistence on linear lighting [T37].
- **2011: first full production PBR**, in Black Ops [T45]:
  - normalised Blinn-Phong;
  - correct-form Schlick;
  - prefiltered, normalised probes;
  - normal variance baked into gloss;
  - Lambert diffuse.
- **2012–2014: PBR plus its side effects.**
  - Specular aliasing becomes the price of PBR [T55] [T66].
  - Ambient terms that break energy balance get removed [T66].
  - Area-light specular and new specular-power encodings appear in UE4 [T54].
- **Diffuse barely moved in this course.** Lambert stays the default. Destiny's painted BRDFs [T58] and Ryse's MERL comparisons [T66] are the main departures visible in these decks.

### 3.4 Ambient occlusion

| Year | Talk | Step |
|---|---|---|
| 2007 | CryEngine 2 | Invents SSAO; ambient-only [T19] |
| 2008 | StarCraft II | Normal-oriented hemisphere, artist falloff, bilateral blur, reduced-res depth [T24] |
| 2011 | Battlefield 3 | HBAO on high-end PC. Console line-sampled volumetric obscurance at one third of HBAO's cost, with halos accepted [T44] |
| 2012 | Vicarious Visions, UE4 | Horizon-style SSAO with normals and interleaved rotations [T49] [T54] |
| 2014 | Ryse | Directional occlusion plus top-down large-scale AO [T66] |
| 2015 | Quantum Break, Epic | Temporally accumulated horizon AO [T78]; distance-field AO [T81] |

The direction is towards horizon-based, normal-aware, multi-scale AO, and increasingly towards **temporal accumulation of AO samples** [T78] [T81].

### 3.5 GI and reflections

- **GI:** baked lightmaps and SH [T7] [T20], then dynamic research systems (LPV [T26], SVOGI [T54], Dust 514 cones [T50]), then a return to precomputation that can be relit (Enlighten [T32], Quantum Break [T78]).
  - Two of the three headline dynamic systems were openly flagged with leaking or instability by their authors [T26] [T54].
- **Reflections:** probes [T45], then tiered SSR, proxies and probes (Thief [T70], KZ:SF [T72]), then stochastic, BRDF-importance-sampled SSR with temporal reuse [T74].

### 3.6 Volumetrics and post

- **Volumetrics:** ray-marched god rays, then froxel volumes (Wronski 2014 [T68]), then physically based, jittered, temporally integrated froxels (Frostbite 2015 [T73]). Cloud raymarching amortised over 16 frames (Horizon [T75]).
- **Post:** physically parameterised DOF and motion blur [T63] [T64], tile-based gather filters [T49] [T63], and pyramid bloom [T54] [T64]. Sampling-noise design (IGN) is presented as a temporal-stability tool [T64].

---

## 4. Agreement and disagreement with Threat Interactive

Each row pairs what TI says (linked to his video at the timestamp, as in the companion doc) with what the original authors said in the course.

**Verdict labels:**
- **Agrees:** the authors made the same case.
- **Partly:** they made it with caveats TI omits, or TI's attribution differs from the deck.
- **Conflicts:** the authors argued the opposite, or their design contradicts TI's characterisation.

### 4.1 Talks that originate techniques TI praises

| Technique TI praises | Origin in this course | What the authors claimed | TI's characterisation | Verdict |
|---|---|---|---|---|
| **Two-frame temporal AA, no accumulation buffer** | SMAA 2TX/4x, recapped in Sousa 2013 [T63]. Drobot's HRAA 2014 [T67] | 2TX blends two sub-pixel-jittered frames with velocity-length weighting: sharp, reasonably stable. Drobot: exponential history can't remove samples, never converges and "fizzes"; use two unique frames | "Two frames only… at 60 FPS that can't ghost-trail (Decima 2017, original SMAA T2x)" [▶ 1:25:18](https://youtu.be/SnNm7rSSvlg?t=5118) | **Agrees** with Drobot and the 2TX design. **But** Sousa's own 2013 talk replaced 2TX with the accumulation-buffer SMAA 1TX, citing 2TX's failure on transparency, lighting changes and missing velocities [T63]. Ryse shipped 1TX [T66] |
| **Reference SMAA (Crysis 3)** | Sousa 2013 [T63]; Ryse 2014 [T66] | SMAA combined with MSAA and temporal is a "balanced cost/quality trade-off" | Original Crysis 3 SMAA is the reference; later ports are broken [▶ 1:20:57](https://youtu.be/SnNm7rSSvlg?t=4857) | **Agrees** on quality. Note that Crytek's next title moved to 1TX |
| **MSAA in deferred** | Sousa 2013 deferred MSAA [T63]; Engel 2009 [T27]; HRAA coverage [T67]. The Order 2015 kept MSAA, but on Forward+ [T79] | Workable with per-sample masks, stencil batching and pixel-frequency shortcuts. "Simple theory, troublesome practice": it breaks as features are added, so design it in up front | MSAA "belongs in every deferred renderer"; if it's expensive, the prepass, G-buffer or stencil is broken [▶ 0:53](https://youtu.be/SxCMaTEoBoI?t=53) | **Partly.** Sousa agrees it is feasible and that discipline is the issue. Kaplanyan [T34], Karis [T65] and Ryse [T66] give hardware reasons (bandwidth, ESRAM size) that TI tends to treat as excuses |
| **Specular AA at the source** | Lazarov 2011 [T45]; Hill & Baker 2012 [T55]; Ryse 2014 [T66]; UE4 Elemental's G-buffer Toksvig pass [T54] | Bake normal variance into gloss or roughness (Toksvig, LEAN). Ryse adds a screen-space variance filter for decals and wetness | Custom mip filtering plus geometric specular AA, "never solve it with TAA" [▶ 11:17](https://youtu.be/jNR5EiqA05c?t=677) | **Agrees.** Even Karis says to do this "when you can" [T65] |
| **Stencil-volume deferred lighting** | Engel 2009 lists depth-fail stencil light volumes, crediting Killzone 2 [T27]; StarCraft II uses stencil with deferred lights [T24] | A bandwidth optimisation for light-volume rendering | "Most efficient architecture" [▶ 7:56](https://youtu.be/cugr_pRlRt0?t=476) | **Agrees** with the 2008–09 talks. The course itself then moved to tiled and clustered methods [T60] |
| **Albedo-free lighting buffer (Fox Engine)** | Light pre-pass, Engel 2009 [T27]; CE3 "partial deferred lighting" [T34] | Smaller G-buffer and easier MSAA. Kaplanyan's cost: limited material variety. Tatarchuk's cost: no cheap decals [T58] | Fox saves "24 bits per light" [▶ 4:53](https://youtu.be/aB5qxp6SPPQ?t=293) | **Agrees** on bandwidth. The authors flag material and decal limits that TI doesn't discuss |
| **Material-ID → lookup BRDF** | Destiny 2013 [T58] | 8-bit IDs index artist-painted BRDF curves and specular tint inside a 96-bit G-buffer | Fox Engine's ID-indexed specular "stands in for 24-bit specular" [▶ 1:13](https://youtu.be/aB5qxp6SPPQ?t=73) | **Agrees** (same pattern) |
| **Static shadow caching** | Insomniac CSM caching and scrolling 2012 [T53]; Ryse static shadow map 2014 [T66] | Cache static geometry, scroll or time-slice updates. Ryse: 128 MB, 10–15 ms full update, 40–60% fewer shadow draw calls | Black Ops III's cache is "one of his favorite optimizations" [▶ 6:01](https://youtu.be/cugr_pRlRt0?t=361) | **Agrees.** Insomniac's scheme copies the cached map every frame [T53], which TI elsewhere warns against for high-resolution maps [▶ 5:02](https://youtu.be/T1MKlxM04L4?t=302) |
| **Dedicated character shadow maps** | Ryse 2014 [T66] | Tight-bounds character map, max-blended into the shadow mask | "Detroit, Ryse… well under 1 ms" [▶ 12:18](https://youtu.be/N6sLJhI_Fmg?t=738) | **Agrees** |
| **Distance-field far shadows** | Wright 2015 [T81] | SDF ray-traced shadows for the directional light; rigid meshes only, CSM kept for animated content | Far cascades should use DF shadows [▶ 7:58](https://youtu.be/SYUL1tt_olk?t=478) | **Agrees.** Wright's DF *AO* relies on temporal reuse and TAA velocities and costs 3.7 ms on PS4 [T81], which TI's AO rules would object to |
| **Partial prepass of big occluders** | AC Unity 2015 [T82] | About 300 best occluders in about 0.6 ms, feeding Hi-Z and GPU culling. Cluster depth sorting gives "similar gain to a prepass" | Partial, textureless prepass ≤0.3 ms [▶ 2:29](https://youtu.be/SxCMaTEoBoI?t=149) | **Agrees** in principle |
| **Forward+ needs a full prepass** | Persson 2013 [T60] | Forward+ "forces" a pre-Z pass | Deferred preferred because Forward+ usually needs a full prepass [▶ 2:37](https://youtu.be/SxCMaTEoBoI?t=157) | **Agrees** |
| **Tight particle geometry** | Persson 2012 particle trimming [T57] | Automatic 4–8-vertex hulls; cloud atlas more than 2× faster | Tight cutout quads; Fox renders a big particle scene in about 1 ms ([companion §15](../RENDERING-PHILOSOPHY.md#15-transparency-vfx-foliage--hair); Overwatch 2 counter-example [▶ 10:58](https://youtu.be/ljWylilACdI?t=658)) | **Agrees** |
| **Separable motion blur** | Sousa 2013, citing his own 2008 work [T63] | Separable two-pass reconstruction: 6+6 taps, 0.47 ms at 1080p on an HD 7970 | Smooth with a separable pass (Fox, CryEngine 2008) [▶ 7:02](https://youtu.be/cugr_pRlRt0?t=422) | **Agrees.** Sousa's 2013 filter also uses McGuire's tile-max velocity, which TI dislikes (see 4.2) |
| **Kawase bloom** | UE4 Elemental 2012 [T54] | Down-blur and up-blur chain citing Kawase 2004 | MGSV's Kawase bloom is "the best looking bloom" [▶ video](https://youtu.be/N6sLJhI_Fmg) | **Agrees.** UE4 started from the same method |
| **Baked or precomputed GI, relit dynamically** | Enlighten in Frostbite 2010 [T32]; Halo 3 [T20]; Black Ops [T45]; Quantum Break 2015 [T78] | Precompute transport and relight at runtime. Quantum Break rejected voxel cone tracing and VPLs as too costly for the quality | Bake probe or voxel "hints" and relight dynamically [▶ video](https://youtu.be/lJu_DgCHfx4). Quantum Break is listed among his reference games ([companion §18](../RENDERING-PHILOSOPHY.md#18-reference-games-and-what-to-learn-from-each)) | **Agrees.** QB's screen-space AO uses temporal accumulation (4×36 directions) [T78] |
| **Clouds with their own temporal component** | Horizon: Zero Dawn 2015 [T75] | 20 ms naive → about 2 ms by updating 1/16 of quarter-res pixels per frame and reprojecting the rest | AA-independent temporal clouds (KCD2), "every effect owns its temporal stability" [▶ 6:50](https://youtu.be/2IeYOECebTA?t=410) | **Agrees** with the structure: the cloud history is its own, not TAA's |
| **HBAO-class, normal-aware AO** | BF3 2011 (HBAO on PC) [T44]; UE4 Elemental [T54]; QB [T78] | Horizon-based with per-pixel normals; BF3's console path cuts cost to a third | HBAO-style is the reference; SSAO must use normals [▶ 6:05](https://youtu.be/6Ov9GhEV3eE?t=365) | **Agrees** on method. BF3's console variant explicitly accepted halos (4.2) |

### 4.2 Talks that originate techniques TI criticises

| Technique TI criticises | Origin | What the authors claimed | TI's characterisation | Verdict |
|---|---|---|---|---|
| **Karis UE4 TAA (2014)** | Karis [T65] | MSAA too costly with deferred and blind to shading aliasing. Spatial AA unstable. Exponential history (8–16 effective samples), Halton jitter, ~2 px Blackman–Harris filter, YCoCg clip, velocity dilation. *Bias all texture mips.* Reuse TAA as a "noise filter" for SSR and SSAO at no extra cost. Admits: translucency a poor fit, flicker not fully solved, reprojection blur, "needs a lot of perceptual tuning" | The "Karis gimped standard"; infinite-history smear that DLSS later perfected [▶ 6:17](https://youtu.be/5lDkHQ1bxG0?t=377) [▶ 0:43](https://youtu.be/xojL9MdxcRs?t=43) | **Conflicts on goals; matches on mechanics.** Each of TI's specific objections corresponds to a design choice Karis states openly: wide resolve filter [▶ video](https://youtu.be/SnNm7rSSvlg), texture mip bias [▶ 12:51](https://youtu.be/QAbEE9bLfBg?t=771), effects built to need TAA [▶ 6:08](https://youtu.be/lJu_DgCHfx4?t=368). "Infinite history" is technically accurate for an exponential moving average, though Karis says it behaves like 8–16 samples. The *noise-filter* slide is the documented origin of the "temporal smear abuse" pattern TI attacks *(inference)* |
| **Accumulation-buffer TAA in general** | SMAA 1TX 2013 [T63]; KZ:SF 16-frame history (GDC companion); The Order 2015, an un-jittered exponential moving average on top of EQAA [T79]; Frostbite volumetrics 2015 [T73] | More robust than 2-frame blending against signal changes and transparency, with frequency-dependent weights to keep sharpness [T63] | Infinite-history TAA is a no-go [▶ 0:43](https://youtu.be/xojL9MdxcRs?t=43) | **Conflicts.** Drobot [T67] sides with TI on convergence ("fizzing") |
| **Effects that depend on frame TAA** | Karis noise filter [T65]; Stochastic SSR's reuse pattern resolved by TAA [T74]; DFAO's TAA-velocity reuse [T81] | Stochastic sampling plus temporal reuse buys quality cheaply | "Any effect that needs TAA" is a no-go; every effect should self-resolve [▶ 6:50](https://youtu.be/2IeYOECebTA?t=410) | **Conflicts.** This also changes TI's own SSR reference: Frostbite's SSSR, as published, was designed to let TAA finish its resolve [T74] |
| **Wide resolve filters and post-sharpening** | The Order 2015 [T79]; Karis 2014 [T65] | Pettineo: a 2-pixel cubic deliberately trades detail for stability, gives a "soft" look that is "not for everybody", and can be followed by an unsharp mask. Karis: Blackman–Harris about 2 px wide | Wide resolves blur; heavy bundled sharpeners are a no-go [▶ 1:43](https://youtu.be/Ls4QS3F8rJU?t=103) | **Conflicts**, though Pettineo frames it as an art-direction choice, not a universal rule |
| **Interleaved gradient noise** | Jimenez, AW 2014 [T64] | Used with a spiral pattern in an 8-tap shadow filter for *temporal stability* plus rich penumbra steps | "Never IGN — looks awful" [▶ 7:11](https://youtu.be/6Ov9GhEV3eE?t=431) | **Conflicts** on purpose: Jimenez designed IGN for stability. TI judges the visible result without TAA |
| **Tiled max-velocity motion blur** | Vicarious Visions 2012 [T49]; Sousa 2013 [T63] (both after McGuire 2012) | Efficient large-radius dilation. VV alternates centre and neighbourhood samples to hide tile boundaries | Blocky outlines; avoid [▶ 1:45:54](https://youtu.be/SnNm7rSSvlg?t=6354) | **Partly.** The authors knew about tile-boundary artifacts and mitigated them |
| **SSAO halos and missing normals** | CryEngine 2 2007 [T19]; BF3 2011 [T44] | Mittring: SSAO on ambient only. BF3: skipping the bilateral upsample saves 2–2.5 ms on console, and halos "not noticed too much" | Halos, noise and missing normals are SSAO's classic faults [▶ 6:05](https://youtu.be/6Ov9GhEV3eE?t=365) | **Agrees** these exist. They were *deliberate* budget trade-offs on 2011 consoles |
| **SSDO** | Ryse 2014 [T66] | Replaced SSAO with a directional SH-like term, giving contact shadows for direct light | SSDO (Crysis 3, KCD2) is a no-go [▶ 2:00](https://youtu.be/ElBUUMi_L5c?t=120) | **Conflicts** |
| **Reflective shadow maps / LPV** | Kaplanyan 2009 [T26] | 3.3 ms budget on 360/PS3. Admits bleeding through thin geometry and RSM-resolution flicker | Don't implement RSMs; shadow maps plus bakes give the same for free [▶ 50:05](https://youtu.be/SnNm7rSSvlg?t=3005) | **Partly.** The author's own caveats support TI's doubt |
| **Voxel / per-frame GI** | UE4 Elemental SVOGI 2012 [T54] | Leaks through thin walls; cone width trades artifacts against speed; memory management is hard. Ran at 30 fps on a GTX 680 with FXAA | Lumen- and SVOGI-class systems are far slower than baked or relit approaches [▶ 6:18](https://youtu.be/ytUD8UkrY18?t=378) | **Agrees** with the authors' caveats. Quantum Break reached the same conclusion [T78] |
| **Clustered / tiled light culling** | Olsson & Persson 2013 [T60] | Robust worst case, handles depth discontinuities, transparency and MSAA; "it just works" | Measured slower per light-pixel than stencil volumes [▶ video](https://youtu.be/Xh0NsyJgh2g) | **Conflicts.** Different metric: robustness at scale versus cost per pixel at modest light counts *(inference)* |
| **Temporal upscaling** | Dust 514 2012 (720p → 1080p, jitter plus accumulation, net 1.6 ms) [T50]; KZ:SF MP interlace (GDC companion) | Gets "1080p" from 720p on PS3; the KZ team says results are hard to tell from native | Upscaling is the opposite of optimisation [▶ 4:39](https://youtu.be/EFXWXRfaSPE?t=279) | **Conflicts.** These talks are early examples of what TI calls "fake optimisation" |
| **Cluster-based GPU culling** | AC Unity 2015 [T82] | 64-triangle clusters; 10–30% of triangles culled (camera) and 30–80% (shadows) | Cluster culling "always leaks", leads to Nanite [▶ video](https://youtu.be/Q0yfz8GO9ic) | **Partly.** AC Unity used clusters with conventional LODs and materials, not micropolygons |
| **Virtual shadow maps** | AC Unity 2015 (128k², page-based) [T82] | Close to 1:1 shadow-to-screen, render only visible pages | UE VSMs: noise-softened, TAA-dependent [▶ 17:07](https://youtu.be/Q0yfz8GO9ic?t=1027) | **Partly.** TI's complaint is about UE's soft filtering, not paging itself; AC Unity's VSM is a resolution scheme *(inference)* |

### 4.3 Claims TI makes about specific studios, checked against these decks

- **Ryse and Oren–Nayar.**
  - TI cites Ryse as using Oren–Nayar diffuse [▶ video](https://youtu.be/qZtNU-4yqtI).
  - The 2014 Advances deck covers PBR transition, roughness remapping and MERL comparisons, and does **not** mention Oren–Nayar [T66].
  - The claim may come from Crytek's GDC 2014 talk *(not checked here)*.
- **Frostbite SSR "works without TAA".**
  - Contradicted by the original design, which lets TAA resolve the ray-reuse pattern [T74].
  - TI's NFS 2015 observation could still hold for that shipped configuration *(not checked here)*.
- **"Decima" and two-frame TAA.**
  - Killzone Shadow Fall, the Decima precursor, shipped a roughly 16-frame history in 2013, per the GDC 2014 companion deck.
  - TI's two-frame reference is Horizon (2017), which is outside this window.
  - Drobot explicitly calls his 2-frame scheme an "extension" of KZ:SF's method [T67]. *(inference: Guerrilla's approach changed between 2013 and 2017.)*
- **Crysis 3 SMAA as "reference".**
  - Consistent with Sousa's 2013 deck [T63].
  - The same deck also contains Crytek's own argument for moving beyond 2-frame temporal AA.
- **Uncharted / Naughty Dog.** The only Naughty Dog talk in this window [T37] is about character shading:
  - linear-space lighting;
  - a cheap single-pass skin blur;
  - no separate SSS pass in gameplay, for cost reasons.

  This fits TI's view that shading quality should be bought cheaply and targeted *(inference)*. The Last of Us material is on the separate 2016 page.
- **Fox Engine.** Fox Engine was never presented in this course. Its ideas that TI praises (albedo-free lighting buffer, material IDs, stencil lights) all appear in 2009–2013 Advances talks by other studios [T27] [T34] [T58].

### 4.4 Where the course and TI share a philosophy

Even where they reach different conclusions, many speakers argue from TI's premise that quality should be measured per millisecond.

- **Black Ops:** "everything starts and ends with performance", constraints and specialisation over generality [T45].
- **BF3:** "increase performance without visual quality sacrifice" [T44].
- **Rock-Solid Shading:** criticises the industry for accepting temporal aliasing instead of fixing shading at its source [T55].
- **Drobot:** criticises exponential temporal history on convergence grounds [T67].
- **Ryse:** chose LOD switch distances by on-screen triangle size, explicitly to reduce both aliasing and cost [T66].
- **Bowles (2015):** solved stability through sampling design rather than through TAA [T76] [T77].

The main divergence comes in 2014–2015. Epic, Frostbite and Guerrilla adopted stochastic-plus-temporal designs as the way to fit more effects into 33 ms or 16 ms [T65] [T73] [T74]. Drobot [T67] and Sousa's MSAA section [T63] kept arguing for more current-frame samples. TI's position is that the second group was right.

Even The Order [T79], the course's MSAA game, layered exponential-history TAA and a wide resolve on top. *(inference)* By 2015 no Advances speaker presented the full TI recipe: MSAA plus SMAA plus a strictly two-frame temporal step, with a narrow resolve and no effect relying on TAA. Drobot's HRAA comes closest [T67].

---

## 5. Inaccessible or partially read material

- **Read from abstract only.** Several 2006–2008 talks, Cars 2, Separable SSS (158 MB), Oceans (241 MB), Pixel Sync, Journey, Bidirectional Reprojection, Image Quilting, LBP2 voxels and the 2015 volume-sampling deck. Their entries rely on the course-page abstract.
- **Read via secondary copies.** Killzone Shadow Fall [T72] (236 MB) and Frostbite volumetrics [T73] (154 MB) were not downloaded. Facts come from the abstracts, a SlideShare copy of the Frostbite deck, and Guerrilla's GDC 2014 deck, clearly marked as such.
- **CoD: Advanced Warfare [T64].** 416 MB, not downloaded. Facts come from Jorge Jimenez's own [blog post on the talk](https://www.iryoku.com/next-generation-post-processing-in-call-of-duty-advanced-warfare/).
- **CryEngine 3 2011 "Secrets" [T42].** Distributed as a ZIP/PPT and not read. Karis's citation of it for velocity-weighted temporal AA is noted.
- **Old binary .ppt decks** (Engel 2009, Persson 2013, CDPR 2013, LBP 2009) were read by extracting their text records. Layout and figures were lost.

<!-- Talk link references -->

[T1]: https://advances.realtimerendering.com/s2006/Chapter1-Out-of-Core_Rendering_of_Large_Meshes_with_Progressive_Buffers.pdf
[T2]: https://advances.realtimerendering.com/s2006/Sander-Parthenon.pdf
[T3]: https://advances.realtimerendering.com/s2006/Tatarchuk-Rain.pdf
[T4]: https://advances.realtimerendering.com/s2006/Oat-RenderingGooeyMaterials.pdf
[T5]: https://advances.realtimerendering.com/s2006/Tatarchuk-POM.pdf
[T6]: https://advances.realtimerendering.com/s2006/Wenzel-Real-time_Atmospheric_Effects_in_Games.pdf
[T7]: https://advances.realtimerendering.com/s2006/Chapter7-Shading_in_Valve%27s_Source_Engine.pdf
[T8]: https://advances.realtimerendering.com/s2006/Oat-AmbientApetureLighting.pdf
[T9]: https://advances.realtimerendering.com/s2006/Evans-Fast_Approximations_for_Lighting_of_Dynamic_Scenes-print.pdf
[T10]: https://advances.realtimerendering.com/s2007/Drone-Real-Time_Particles_Systems_on_the_GPU_in_Dynamic_Environments%28Siggraph07%29.pdf
[T11]: https://advances.realtimerendering.com/s2007/index.html
[T12]: https://advances.realtimerendering.com/s2007/Green-Surface_Detail_Maps_with_Soft_Self-Shadowing%28Siggraph07%20Course%20Notes%29.pdf
[T13]: https://advances.realtimerendering.com/s2007/Green-Improved_Alpha-Tested_Magnification_for_Vector_Textures_and_Special_Effects%28Siggraph07%29.pdf
[T14]: https://advances.realtimerendering.com/s2007/Tatarchuk-Tessellation%28Siggraph07%29.pdf
[T15]: https://advances.realtimerendering.com/s2007/Boulton-PinataTessellation%28Siggraph07%29.pdf
[T16]: https://advances.realtimerendering.com/s2007/Mitchell-IllustrativeRenderingInTF2%28Siggraph07%20Course%20Notes%29.pdf
[T17]: https://advances.realtimerendering.com/s2007/Andersson-TerrainRendering%28Siggraph07%29-CourseNotes.pdf
[T18]: https://advances.realtimerendering.com/s2007/Oat-Wrinkles%28Siggraph07%29.pdf
[T19]: https://advances.realtimerendering.com/s2007/Mittring-Finding_NextGen_CryEngine2%28Siggraph07%20Course%20Notes%29.pdf
[T20]: https://advances.realtimerendering.com/s2008/SIGGRAPH-Lighting%20of%20Halo%203.pdf
[T21]: https://advances.realtimerendering.com/s2008/SIGGRAPH%202008%20-%20Advanced%20virtual%20texture%20topics.pdf
[T22]: https://advances.realtimerendering.com/s2008/SIGGRAPH2008%20-%20March%20of%20the%20Froblins.pdf
[T23]: https://advances.realtimerendering.com/s2008/SIGGRAPH%202008%20-%20Using%20wavelets%20with%20current%20and%20future%20hardware.pdf
[T24]: https://advances.realtimerendering.com/s2008/SIGGRAPH2008%20-%20StarCraftII.pdf
[T25]: https://advances.realtimerendering.com/s2009/SIGGRAPH%202009%20-%20Lighting%20Research%20at%20Bungie.pdf
[T26]: https://advances.realtimerendering.com/s2009/Light_Propagation_Volumes.pdf
[T27]: https://advances.realtimerendering.com/s2009/LightPrePass.ppt
[T28]: https://advances.realtimerendering.com/s2009/Siggraph2009-BlackRock.pptx
[T29]: https://advances.realtimerendering.com/s2009/Yang-AMD%28Siggraph2009%29.pptx
[T30]: https://advances.realtimerendering.com/s2009/final_alex_siggraph.ppt
[T31]: https://advances.realtimerendering.com/s2010/Ownby,Hall%20and%20Hall%20-%20Toystory3%20%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf
[T32]: https://advances.realtimerendering.com/s2010/Martin-Einarsson-RadiosityArchitecture%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf
[T33]: https://advances.realtimerendering.com/s2010/Yang,%20McKee%20-%20OIT%20and%20Indirect%20Shadows%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf
[T34]: https://advances.realtimerendering.com/s2010/Kaplanyan-CryEngine3%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf
[T35]: https://advances.realtimerendering.com/s2010/Lauritzen-SDSM%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf
[T36]: https://advances.realtimerendering.com/s2010/Salvi-AVSM%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf
[T37]: https://advances.realtimerendering.com/s2010/Hable-Uncharted2%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf
[T38]: https://advances.realtimerendering.com/s2010/Kihl-Destruction%20in%20Frostbite%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf
[T39]: https://advances.realtimerendering.com/s2010/Vlachos-Waterflow%28SIGGRAPH%202010%20Advanced%20RealTime%20Rendering%20Course%29.pdf
[T40]: https://advances.realtimerendering.com/s2011/Chen,%20Silvennoinen,%20Tatarchuk%20-%20Polygon%20Soup%20Worlds%20%28Siggraph%202011%20Advances%20in%20Real-Time%20Rendering%20Course%29.pptx
[T41]: https://advances.realtimerendering.com/s2011/index.html
[T42]: https://advances.realtimerendering.com/s2011/index.html
[T43]: https://advances.realtimerendering.com/s2011/Evans,%20Kirczenow%20-%20Voxels%20in%20LBP2%20%28Siggraph%202011%20Advances%20in%20Real-Time%20Rendering%20Course%29.pdf
[T44]: https://advances.realtimerendering.com/s2011/White,%20BarreBrisebois-%20Rendering%20in%20BF3%20%28Siggraph%202011%20Advances%20in%20Real-Time%20Rendering%20Course%29.pdf
[T45]: https://advances.realtimerendering.com/s2011/Lazarov-Physically-Based-Lighting-in-Black-Ops%20%28Siggraph%202011%20Advances%20in%20Real-Time%20Rendering%20Course%29.pptx
[T46]: https://advances.realtimerendering.com/s2011/Malan%20-%20Real-time%20Texture%20Quilting%20%28Siggraph%202011%20Advances%20in%20Real-Time%20Rendering%20Course%29.pptx
[T47]: https://advances.realtimerendering.com/s2011/Filipov%20-%20Dynamic%20Lights%20in%20GOW3%20%28Siggraph%202011%20Advances%20in%20Real-Time%20Rendering%20Course%29.pptx
[T48]: https://advances.realtimerendering.com/s2011/Penner%20-%20Pre-Integrated%20Skin%20Rendering%20%28Siggraph%202011%20Advances%20in%20Real-Time%20Rendering%20Course%29.pptx
[T49]: https://advances.realtimerendering.com/s2012/Vicarious%20Visions/Vicarious%20Visions%20Siggraph%202012.pdf
[T50]: https://advances.realtimerendering.com/s2012/CCP/Malan-Dust_514_GI_reflections%28Siggraph2012%29.pptx
[T51]: https://advances.realtimerendering.com/s2012/activision/Jimenez-Separable_Subsurface_Scattering_and_Eye_Rendering%28Siggraph2012%29.pptx
[T52]: https://advances.realtimerendering.com/s2012/bosch/Bidirectional%20Iterative%20Reprojection%28Siggraph2012%29.pptx
[T53]: https://advances.realtimerendering.com/s2012/insomniac/Acton-CSM_Scrolling%28Siggraph2012%29.pdf
[T54]: https://advances.realtimerendering.com/s2012/Epic/The%20Technology%20Behind%20the%20Elemental%20Demo%2016x9.pptx
[T55]: https://advances.realtimerendering.com/s2012/Ubisoft/Rock-Solid%20Shading.pdf
[T56]: https://advances.realtimerendering.com/s2012/thatgamecompany/SandRenderingInJourney_thatgamecompany.pptx
[T57]: https://advances.realtimerendering.com/s2012/Avalanche/Persson_GraphicsGemsForGames.pptx
[T58]: https://advances.realtimerendering.com/s2013/Tatarchuk-Destiny-SIGGRAPH2013.pdf
[T59]: https://advances.realtimerendering.com/s2013/2013-07-23-SIGGRAPH-PixelSync.pdf
[T60]: https://advances.realtimerendering.com/s2013/Olsson-SIGGRAPH_2013.pptx
[T61]: https://advances.realtimerendering.com/s2013/ppt_Sig2013_CDPR_Characters_v10.ppt
[T62]: https://advances.realtimerendering.com/s2013/OceanShoestring_SIGGRAPH2013_Online.pptx
[T63]: https://advances.realtimerendering.com/s2013/Sousa_Graphics_Gems_CryENGINE3.pptx
[T64]: https://advances.realtimerendering.com/s2014/sledgehammer/Next-Generation-Post-Processing-in-Call-of-Duty-Advanced-Warfare-v17.pptx
[T65]: https://advances.realtimerendering.com/s2014/epic/TemporalAA.pptx
[T66]: https://advances.realtimerendering.com/s2014/crytek/Sigg14_Schulz_Mader_Ryse_Rendering_Techniques.pptx
[T67]: https://advances.realtimerendering.com/s2014/drobot/HRAA_notes_final.pdf
[T68]: https://advances.realtimerendering.com/s2014/wronski/bwronski_volumetric_fog_siggraph2014.pdf
[T69]: https://advances.realtimerendering.com/s2014/insomniac/Light%20Linked%20List.pptx
[T70]: https://advances.realtimerendering.com/s2014/eidos/eidos_siggraph_2014.pptx
[T71]: https://advances.realtimerendering.com/s2014/wade/siggraph_2014_tessellation_in_call_of_duty_ghosts.pdf
[T72]: https://advances.realtimerendering.com/s2014/valient/Valient_Siggraph14_Killzone.pptx
[T73]: https://advances.realtimerendering.com/s2015/Frostbite%20PB%20and%20unified%20volumetrics.pptx
[T74]: https://advances.realtimerendering.com/s2015/Stochastic%20Screen-Space%20Reflections.pptx
[T75]: https://advances.realtimerendering.com/s2015/The%20Real-time%20Volumetric%20Cloudscapes%20of%20Horizon%20-%20Zero%20Dawn%20-%20ARTR.pdf
[T76]: https://advances.realtimerendering.com/s2015/siggraph15_volsampling.pptx
[T77]: https://advances.realtimerendering.com/s2015/siggraph15_sparkly.pptx
[T78]: https://advances.realtimerendering.com/s2015/SIGGRAPH_2015_Remedy_Notes.pdf
[T79]: https://advances.realtimerendering.com/s2015/rad_siggraph_advances_2015.pptx
[T80]: https://advances.realtimerendering.com/s2015/AlexEvans_SIGGRAPH-2015-sml.pdf
[T81]: https://advances.realtimerendering.com/s2015/DynamicOcclusionWithSignedDistanceFields.pdf
[T82]: https://advances.realtimerendering.com/s2015/aaltonenhaar_siggraph2015_combined_final_footer_220dpi.pdf
