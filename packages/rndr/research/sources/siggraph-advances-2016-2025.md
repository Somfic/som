# SIGGRAPH "Advances in Real-Time Rendering in Games", 2016–2026, Phase by Phase

A synthesis of every technical talk in the SIGGRAPH *Advances in Real-Time Rendering in Games* course from 2016 through 2026, organized with the same phase headings as the companion document [RENDERING-PHILOSOPHY.md](../RENDERING-PHILOSOPHY.md) (Threat Interactive's positions). Course index: <https://advances.realtimerendering.com/>. The course has been organized by Natalya Tatarchuk throughout this period.

**How this was made.**
- Each year's course page was read for the talk list and abstracts.
- Every slide deck or course-notes PDF linked from those pages was downloaded and text-searched. That includes the speaker notes inside the PPTX-only decks, which were read directly from the PPTX files. The search targeted reported costs (ms, hardware, resolution), stated budgets and the limitations the authors admit.
- Everything below is paraphrased. Short quoted fragments are coined terms or slide titles only.

**Conventions.**
- Each bullet links to the talk's slides (or to the year page when no slides were posted).
- *(Inference)* marks my own reading rather than something the authors state.
- Costs are given exactly as the authors reported them, with hardware and resolution. Threat Interactive (TI) measures on an RTX 3060 at native 1080p. Most of these talks report base PS4, PS5 or Xbox Series X, often at a dynamic or upscaled resolution. The numbers are **not directly comparable** across the two documents.
- "TI" refers to the companion document and the Threat Interactive videos it cites.

**Scope notes.**
- Several talks that TI discusses most were **not** given at Advances. They are covered in [§1.1](#11-related-talks-outside-advances-20162026-for-context) as context, linked to their real venues:
  - Karis's TAA (Advances 2014).
  - GTAO (Physically Based Shading course 2016).
  - GT7 tonemapping (Physically Based Shading course 2025).
  - Virtual Shadow Maps, TSR, Days Gone, Bend's screen-space shadows and radiance cascades (other venues).
- The 2026 course (July 2026) is included because its materials are posted. The filename keeps "2025" for continuity with the request.

---

## 1. All talks

Tags: **AA** anti-aliasing/upscaling · **ARCH** frame architecture · **ATM** sky/atmosphere/clouds · **AO** · **BRDF** materials/shading · **GEO** geometry/LOD/culling · **GI** global illumination · **HAIR** · **LIGHT** direct lighting · **PT/RT** ray/path tracing · **POST** post-processing · **REFL** reflections · **SHAD** shadows · **TOOLS** workflow · **VFX/TRANS** particles/transparency · **WATER** · **TRENDS** course framing.

| Year | Title | Speakers | Studio / game | Tags | Link |
|---|---|---|---|---|---|
| 2016 | Volumetric Global Illumination at Treyarch | JT Hooker | Treyarch / Black Ops III | GI | [PPTX](https://advances.realtimerendering.com/s2016/Volumetric%20Global%20Illumination%20at%20Treyarch.pptx) |
| 2016 | Deferred Lighting in Uncharted 4 | Ramy El Garawany | Naughty Dog / Uncharted 4 | ARCH, LIGHT | [PPTX](https://advances.realtimerendering.com/s2016/s16_ramy_final.pptx) |
| 2016 | Real-Time Area Lighting: a Journey from Research to Production | Stephen Hill, Eric Heitz | Ubisoft / Unity (LTC) | LIGHT, BRDF | [PDF](https://advances.realtimerendering.com/s2016/s2016_ltc_rnd.pdf) |
| 2016 | Rendering Rapids in Uncharted 4 | Carlos Gonzalez-Ochoa | Naughty Dog | WATER | [PPTX](https://advances.realtimerendering.com/s2016/Rendering%20rapids%20in%20Uncharted%204.pptx) |
| 2016 | Aggregate G-Buffer Anti-Aliasing in UE4 | Louis Bavoil, Cyril Crassin | NVIDIA / UE4 | AA | [PDF](https://advances.realtimerendering.com/s2016/AGAA_UE4_SG2016_6.pdf) |
| 2016 | The devil is in the details: idTech 666 | Tiago Sousa, Jean Geffroy | id Software / DOOM (2016) | ARCH, LIGHT, SHAD | [PDF](https://advances.realtimerendering.com/s2016/Siggraph2016_idTech6.pdf) · [PPTX](https://advances.realtimerendering.com/s2016/Siggraph2016_idTech6.pptx) |
| 2016 | Temporal Antialiasing in Uncharted 4 | Ke Xu | Naughty Dog | AA | [PPTX](https://advances.realtimerendering.com/s2016/s16_Ke.pptx) |
| 2016 | Filmic SMAA: Sharp Morphological and Temporal AA | Jorge Jimenez | Activision / Call of Duty | AA | [PPTX](https://advances.realtimerendering.com/s2016/Filmic%20SMAA%20v7.pptx) |
| 2016 | The Process of Creating Volumetric-based Materials in Uncharted 4 | Yibing Jiang | Naughty Dog | BRDF, HAIR | [PPTX](https://advances.realtimerendering.com/s2016/The%20Process%20of%20Creating%20Volumetric-based%20Materials%20in%20Uncharted%204.pptx) |
| 2017 | Nubis: Authoring Real-Time Volumetric Cloudscapes with the Decima Engine | Andrew Schneider | Guerrilla / Horizon Zero Dawn | ATM | [PDF](https://advances.realtimerendering.com/s2017/Nubis%20-%20Authoring%20Realtime%20Volumetric%20Cloudscapes%20with%20the%20Decima%20Engine%20-%20Final%20.pdf) |
| 2017 | Crest: Novel Ocean Rendering Techniques in an Open Source Framework | Huw Bowles | Studio Gobo | WATER, GEO | [PPTX](https://advances.realtimerendering.com/s2017/Ocean_SIGGRAPH17_Final.pptx) |
| 2017 | Precomputed Lighting in Call of Duty: Infinite Warfare | Michał Iwanicki, Peter-Pike Sloan | Activision | GI | [PDF](https://advances.realtimerendering.com/s2017/Precomputed%20Lighting%20in%20CoD%20IW_20_PPS.pdf) |
| 2017 | Dynamic Temporal Antialiasing in Call of Duty: Infinite Warfare | Jorge Jimenez | Activision | AA | [year page](https://advances.realtimerendering.com/s2017/index.html) (no slides posted) |
| 2017 | The Destiny Particle Architecture | Brandon Whitley | Bungie / Destiny 2 | VFX, TOOLS | [PPTX](https://advances.realtimerendering.com/s2017/Destiny_Particle_Architecture_Siggraph_Advances_2017.pptx) |
| 2017 | Decima Engine: Advances in Lighting and AA | Giliam de Carpentier, Kohei Ishiyama | Guerrilla / Kojima Productions | AA, LIGHT, ATM | [PDF](https://advances.realtimerendering.com/s2017/DecimaSiggraph2017.pdf) |
| 2017 | Optimized Pixel-Projected Reflections for Planar Reflectors | Adam Cichocki | Microsoft | REFL | [PDF w/ notes](https://advances.realtimerendering.com/s2017/PixelProjectedReflectionsAC_v_1.92_withNotes.pdf) |
| 2017 | Improved Culling for Tiled and Clustered Rendering | Michał Drobot | Infinity Ward / CoD:IW | ARCH, LIGHT | [PDF](https://advances.realtimerendering.com/s2017/2017_Sig_Improved_Culling_final.pdf) |
| 2018 | The Challenges of Rendering an Open World in Far Cry 5 | Steve McAuley | Ubisoft | WATER, GI, POST | [PDF w/ notes](https://advances.realtimerendering.com/s2018/The%20Challenges%20of%20Rendering%20an%20Open%20World%20in%20Far%20Cry%205%20%28With%20Notes%29.pdf) |
| 2018 | Material Advances in Call of Duty: WWII | Danny Chan | Sledgehammer | BRDF, AA | [PDF](https://advances.realtimerendering.com/s2018/MaterialAdvancesInWWII.pdf) · [notes](https://advances.realtimerendering.com/s2018/MaterialAdvancesInWWII-course_notes.pdf) |
| 2018 | A Life of a Bokeh | Guillaume Abadie | Epic / UE 4.20 | POST | [PPTX](https://advances.realtimerendering.com/s2018/2018-08-13-SIGGRAPH-A-Life-of-a-Bokeh.pptx) |
| 2018 | The Road toward Unified Rendering with Unity's HDRP | Sébastien Lagarde, Evgenii Golubev | Unity | ARCH, BRDF, ATM | [PDF](https://advances.realtimerendering.com/s2018/Siggraph%202018%20HDRP%20talk_with%20notes.pdf) |
| 2018 | Efficient Screen-Space SSS Using Burley's Normalized Diffusion | Evgenii Golubev | Unity | BRDF | [PDF](https://advances.realtimerendering.com/s2018/Efficient%20screen%20space%20subsurface%20scattering%20Siggraph%202018.pdf) |
| 2018 | Real-Time Rendering's Next Frontier: Lessons from Offline Ray Tracing | Matt Pharr | NVIDIA | RT | [PDF](https://advances.realtimerendering.com/s2018/Pharr%20-%20Advances%20in%20RTR%20-%20Real-time%20Ray%20Tracing.pdf) |
| 2018 | Real-Time Ray Tracing of Correct\* Soft Shadows | Stephen Hill, Morgan McGuire (Eric Heitz) | Lucasfilm / NVIDIA / Unity | SHAD, RT | [PDF](https://advances.realtimerendering.com/s2018/s2018_real_time_correct_soft_shadows.pdf) |
| 2019 | A Journey Through Implementing Multiscattering BRDFs and Area Lights | Steve McAuley | Ubisoft | BRDF, LIGHT | [PPTX](https://advances.realtimerendering.com/s2019/A%20Journey%20Through%20Implementing%20Multiscattering%20BRDFs%20and%20Area%20Lights.pptx) |
| 2019 | Leveraging Real-Time Ray Tracing to Build a Hybrid Game Engine | Anis Benyoub | Unity HDRP | RT | [PDF](https://advances.realtimerendering.com/s2019/Benyoub-DXR%20Ray%20tracing-%20SIGGRAPH2019-final.pdf) |
| 2019 | Strand-based Hair Rendering in Frostbite | Sebastian Tafuri | EA Frostbite | HAIR | [PDF](https://advances.realtimerendering.com/s2019/hair_presentation_final.pdf) |
| 2019 | Mesh Shading: Towards Greater Efficiency of Geometry Processing | Yury Uralsky | NVIDIA | GEO | [PPTX](https://advances.realtimerendering.com/s2019/Mesh_shading_SIG2019.pptx) |
| 2019 | Interactive Wind and Vegetation in God of War | Sean Feeley | Sony Santa Monica | GEO, TOOLS | [PPTX](https://advances.realtimerendering.com/s2019/Feeley-Advances_in_RTR-Interactive_Wind_in_God_of_War-web.pptx) |
| 2019 | Multi-resolution Ocean Rendering in Crest Ocean System | Huw Bowles | Electric Square | WATER | [PPTX](https://advances.realtimerendering.com/s2019/CrestSIGGRAPH2019-Final-for_web.pptx) |
| 2019 | Creating the Atmospheric World of Red Dead Redemption 2 | Fabian Bauer | Rockstar | ATM, GI | [PPTX](https://advances.realtimerendering.com/s2019/slides_public_release.pptx) |
| 2020 | Software-Based Variable Rate Shading in Call of Duty: Modern Warfare | Michał Drobot | Infinity Ward | ARCH, AA | [PPTX](https://advances.realtimerendering.com/s2020/Drobot-SIGGRAPH_2020_VRS_Final.pptx) |
| 2020 | Rendering the Hellscape of Doom Eternal | Jean Geffroy, Axel Gneiting, Yixin Wang | id Software | ARCH, GEO | [PDF](https://advances.realtimerendering.com/s2020/RenderingDoomEternal.pdf) |
| 2020 | From Ray to Path Tracing: Navigating through Dimensions | Emmanuel Turquin | Unity | PT | [PPTX](https://advances.realtimerendering.com/s2020/Turquin%20-%20From%20Ray%20to%20Path%20Tracing%20-%20SIGGRAPH%202020%20Presentation.pptx) |
| 2020 | Precomputed Lighting Advances in Call of Duty: Modern Warfare | Peter-Pike Sloan, Ari Silvennoinen | Activision | GI | [PPTX](https://advances.realtimerendering.com/s2020/Sloan-Sig20_V20_crop.pptx) |
| 2020 | The Technical Art of The Last of Us Part II | Waylon Brinck, Steven Tang | Naughty Dog | BRDF, TOOLS | [PPTX](https://advances.realtimerendering.com/s2020/NaughtyDog_TechArt_TLOU2-final.pptx) |
| 2021 | Improved Spatial Upscaling through FidelityFX Super Resolution | Timothy Lottes, Kleber Garcia | Unity / AMD FSR1 | AA | [PDF](https://advances.realtimerendering.com/s2021/Unity%20AMD%20FSR%20-%20SIGGRAPH%202021.pdf) |
| 2021 | Experimenting with Concurrent Binary Trees for Large-Scale Terrain | Deliot, Dupuy, Rijnen, Yao | Unity | GEO | [PDF](https://advances.realtimerendering.com/s2021/Siggraph21%20Terrain%20Tessellation.pdf) |
| 2021 | A Deep Dive into Nanite Virtualized Geometry | Brian Karis, Rune Stubbe, Graham Wihlidal | Epic / UE5 | GEO, ARCH, SHAD | [PDF](https://advances.realtimerendering.com/s2021/Karis_Nanite_SIGGRAPH_Advances_2021_final.pdf) |
| 2021 | Large-Scale Global Illumination at Activision | Ari Silvennoinen | Activision | GI | [PPTX](https://advances.realtimerendering.com/s2021/Silvennoinen%20-%20SIGGRAPH%202021%20Advances_slim.pptx) |
| 2021 | Real-Time Samurai Cinema: Lighting, Atmosphere, and Tonemapping in Ghost of Tsushima | Jasmin Patry | Sucker Punch | GI, ATM, POST | [PDF](https://advances.realtimerendering.com/s2021/jpatry_advances2021.pdf) · [HTML](https://advances.realtimerendering.com/s2021/jpatry_advances2021/index.html) |
| 2021 | Radiance Caching for Real-Time Global Illumination | Daniel Wright | Epic / UE5 (Lumen) | GI | [PPTX](https://advances.realtimerendering.com/s2021/Radiance%20Caching%20for%20real-time%20Global%20Illumination%20%28SIGGRAPH%202021%29.pptx) |
| 2021 | Global Illumination Based on Surfels (GIBS) | Halen, Brinck, Hayward, Bei | EA SEED / Frostbite | GI, RT | [PDF](https://advances.realtimerendering.com/s2021/SIGGRAPH%20Advances%202021%20-%20Surfel%20GI.pdf) |
| 2022 | Bisection-Based Triangulation of Catmull-Clark Subdivision | Jonathan Dupuy, Thomas Deliot | Unity | GEO | [paper](https://advances.realtimerendering.com/s2022/LebCatmullClark.pdf) |
| 2022 | Lumen: Real-time Global Illumination in Unreal Engine 5 | Daniel Wright, Krzysztof Narkowicz, Patrick Kelly | Epic | GI, REFL, RT | [PDF](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Lumen-Wright%20et%20al.pdf) |
| 2022 | Ray Tracing Open Worlds in Unreal Engine 5 | Aleksander Netzel, Tiago Costa | Epic / Matrix Awakens | RT | [PPTX](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-RayTracingOpenWorlds-NetzelCosta.pptx) |
| 2022 | Nubis, Evolved: Real-Time Volumetric Clouds for Skies, Environments, and VFX | Andrew Schneider | Guerrilla / Horizon Forbidden West | ATM | [PDF](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-NubisEvolved-NoVideos.pdf) |
| 2022 | Probe-based lighting, strand hair and hair shading in Unity's 'Enemies' | Ciardi, Pedersen, Parsaie | Unity Demo Team | GI, HAIR | [PDF](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Enemies-Ciardi%20et%20al.pdf) |
| 2022 | Real-time Cluster Path Tracing for Remote Rendering | Feng Xie | Meta Reality Labs | PT | [PDF](https://advances.realtimerendering.com/s2022/cluster_advances_final.pdf) |
| 2022 | Rendering Water in Horizon Forbidden West | Hugh Malan | Guerrilla | WATER | [PDF](https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Water-Malan.pdf) |
| 2023 | HypeHype Mobile Rendering Architecture | Sebastian Aaltonen | HypeHype | ARCH | [PDF](https://advances.realtimerendering.com/s2023/AaltonenHypeHypeAdvances2023.pdf) |
| 2023 | Nubis³: Methods (and madness) to model and render immersive real-time voxel-based clouds | Andrew Schneider | Guerrilla / HFW Burning Shores | ATM | [PDF](https://advances.realtimerendering.com/s2023/Nubis%20Cubed%20%28Advances%202023%29.pdf) |
| 2023 | Large-Scale Terrain Rendering in Call of Duty | Stéphane Etienne | Activision | GEO | [PDF](https://advances.realtimerendering.com/s2023/Etienne%28ATVI%29-Large%20Scale%20Terrain%20Rendering%20with%20notes%20%28Advances%202023%29.pdf) |
| 2023 | Authoring Materials That Matter – Substrate in UE5 | Sébastien Hillaire, Charles de Rousiers | Epic | BRDF, ARCH | [PDF](https://advances.realtimerendering.com/s2023/2023%20Siggraph%20-%20Substrate.pdf) |
| 2023 | The Rendering of The Callisto Protocol | Jorge Jimenez, Miguel Petersen | Striking Distance | BRDF, RT, SHAD, POST | [PDF w/ notes](https://advances.realtimerendering.com/s2023/SIGGRAPH2023-Advances-The-Rendering-of-The-Callisto-Protocol-JimenezPetersen.pdf) |
| 2024 | Trends intro (Part I) | Natalya Tatarchuk | Activision | TRENDS | [PDF](https://advances.realtimerendering.com/s2024/content/Tatarchuk-Intro/Tatarchuk-PartI-Intro-SIGGRAPH_Advances_2024.pdf) |
| 2024 | Neural Light Grid: Modernizing Irradiance Volumes with ML | Michał Iwanicki | Activision / CoD | GI | [PDF](https://advances.realtimerendering.com/s2024/content/Iwanicki/Advances_SIGGRAPH_2024_Neural_LightGrid.pdf) |
| 2024 | Seamless Rendering on Mobile: Adaptive LOD Pipeline | Shun Cao | Tencent | GEO | [PDF](https://advances.realtimerendering.com/s2024/content/Cao-NanoMesh/AdavanceRealtimeRendering_NanoMesh0810.pdf) |
| 2024 | Flexible and Extensible Shader Authoring in Frostbite with Serac | Simon Taylor | EA Frostbite | TOOLS | [PPTX](https://advances.realtimerendering.com/s2024/content/EA-Serac/Flexible%20and%20Extensible%20Shader%20Authoring%20in%20Frostbite%20with%20Serac-SIGGRAPH2024Advances_8.2.2024.pptx) |
| 2024 | Announcing the CoD Open-Source USD Caldera Data Set | Michael Vance | Activision | TOOLS | [PPTX](https://advances.realtimerendering.com/s2024/content/Vance/Advances_2024_Caldera_Atvi_new_template.pptx) |
| 2024 | Variable Rate Shading with Visibility Buffer Rendering | John Hable | Visible Threshold | ARCH, GEO | [PPTX](https://advances.realtimerendering.com/s2024/content/Hable/Advances_SIGGRAPH_2024_VisibilityVRS-SIGGRAPH_Advances_2024.pptx) |
| 2024 | Shipping Dynamic Global Illumination in Frostbite | Diede Apers | EA Frostbite / Skate, CFB25 | GI, RT | [PDF](https://advances.realtimerendering.com/s2024/content/EA-GIBS2/Apers_Advances-s2024_Shipping-Dynamic-GI.pdf) |
| 2024 | Hemispherical Lighting Insights from Call of Duty | Thomas Roughton | Activision | GI, AO | [PDF](https://advances.realtimerendering.com/s2024/content/Roughton/SIGGRAPH%20Advances%202024%20-%20Hemispheres%20Presentation%20Notes.pdf) |
| 2024 | Achieving Scalable Performance for Large-Scale Components with CBTs | Anis Benyoub, Jonathan Dupuy | Intel | GEO | [PDF](https://advances.realtimerendering.com/s2024/content/Intel/large_scale_cbt_slides_siggraph_advances_2024.pdf) |
| 2025 | A 20th-Year Retrospective, and a Look Ahead | Natalya Tatarchuk | Activision | TRENDS | [PDF](https://advances.realtimerendering.com/s2025/content/Advances_s2025_Tatarchuk_partI.pdf) |
| 2025 | Adaptive Voxel-Based Order-Independent Transparency | Michał Drobot | Activision / CoD | TRANS | [PDF](https://advances.realtimerendering.com/s2025/content/AVBOIT_SIG2025_MDROBOT-final.pdf) |
| 2025 | Ray Tracing the World of Assassin's Creed Shadows | Luc Leblanc, Melino Conte | Ubisoft / Anvil | GI, RT | [PDF](https://advances.realtimerendering.com/s2025/content/Advances%202025%20-%20Raytracing%20the%20world%20of%20Assassin%27s%20Creed%20Shadows.pdf) |
| 2025 | Strand-based Hair and Fur Rendering in Indiana Jones and the Great Circle | Sergei Kulikov | MachineGames | HAIR | [PDF](https://advances.realtimerendering.com/s2025/content/Strand%20Hair%20in%20IJGC%20-%20Final%20Slides%20%28Post-Conference%29.pdf) |
| 2025 | Fast as Hell: idTech8 Global Illumination | Tiago Sousa | id Software / DOOM: The Dark Ages | GI, RT | [PDF](https://advances.realtimerendering.com/s2025/content/SOUSA_SIGGRAPH_2025_Final.pdf) |
| 2025 | Stochastic Tile-Based Lighting in HypeHype | Jarkko Lempiäinen | HypeHype | LIGHT | [PDF](https://advances.realtimerendering.com/s2025/content/s2025_stb_lighting_v1.1_notes.pdf) |
| 2025 | Real-Time SSS via Hybrid ReSTIR Path Tracing and Diffusion | Tanki Zhang | NVIDIA | BRDF, PT | [PDF](https://advances.realtimerendering.com/s2025/content/sss-siggraph-2025-advances-published.pdf) |
| 2025 | MegaLights: Stochastic Direct Lighting in UE5 | Krzysztof Narkowicz, Tiago Costa | Epic | LIGHT, SHAD, RT | [PDF](https://advances.realtimerendering.com/s2025/content/MegaLights_Stochastic_Direct_Lighting_2025.pdf) |
| 2026 | Game and Rendering Trends, a 2026 Take | Natalya Tatarchuk | Activision | TRENDS | [year page](https://advances.realtimerendering.com/s2026/index.html) |
| 2026 | Speeding up Path Tracing via ORCA (Online Radiance Cache Acceleration) | Jon Greenberg | EA SEED | PT | [PPTX](https://advances.realtimerendering.com/s2026/content/ORCA%20Siggraph%20r3.4_%20Advances.pptx) |
| 2026 | Upgrading PSSR on PlayStation 5 Pro | Daniel Craig | Sony Interactive Entertainment | AA | [PDF](https://advances.realtimerendering.com/s2026/content/siggraph2026_advances_dcraig_v1_0_publish.pdf) |
| 2026 | Variable Rate Ray Tracing in Call of Duty: Modern Warfare 4 | Michał Olejnik | Infinity Ward | RT, SHAD | [PDF](https://advances.realtimerendering.com/s2026/content/SIGGRAPH2026%20-%20Micha%C5%82%20Olejnik%20-%20Variable%20Rate%20Ray%20Tracing%20in%20COD%20MW4.pdf) |
| 2026 | Smolder: Real-Time Volumetric Effect Rendering in Glacier and 007 First Light | Alexander Mueller | IO Interactive | VFX, ATM | [PDF](https://advances.realtimerendering.com/s2026/content/AlexanderMueller_Smolder_Siggraph26.pdf) |
| 2026 | SLIM: Scaling User-Generated 3D Worlds on Roblox | Sergey Makeev | Roblox | GEO, TOOLS | [PDF](https://advances.realtimerendering.com/s2026/content/SMAK_SIG26_SLIM-Scaling_User-Generated_3D_Worlds_on_Roblox_8_Aug_2026.pdf) |
| 2026 | Adaptive Tessellation and Subdivision | John Hable | Meta | GEO | [PDF](https://advances.realtimerendering.com/s2026/content/Adaptive%20Tessellation%20and%20Subdivision_7.pdf) |

**Count:** 79 talks: 76 technical talks plus 3 trends talks by the organizer (2024–2026).

### 1.1 Related talks outside Advances 2016–2026 (for context)

| Talk | Venue | Why it matters here | Link |
|---|---|---|---|
| High-Quality Temporal Supersampling (Brian Karis) | Advances **2014** | The UE4 TAA that TI calls the "Karis gimped standard" | [PPTX](https://advances.realtimerendering.com/s2014/epic/TemporalAA.pptx) · [2014 page](https://advances.realtimerendering.com/s2014/index.html) |
| Stochastic Screen-Space Reflections (Tomasz Stachowiak) | Advances **2015** | The Frostbite SSR TI praises in NFS 2015 | [PPTX](https://advances.realtimerendering.com/s2015/Stochastic%20Screen-Space%20Reflections.pptx) · [2015 page](https://advances.realtimerendering.com/s2015/index.html) |
| Real-Time Volumetric Cloudscapes of Horizon Zero Dawn (Schneider) | Advances **2015** | Origin of the Nubis cloud line | [2015 page](https://advances.realtimerendering.com/s2015/index.html) |
| Practical Real-Time Strategies for Accurate Indirect Occlusion (GTAO; Jimenez, Wu, Pesce, Jarabo) | SIGGRAPH 2016 Physically Based Shading course | TI calls GTAO overrated | [PBS 2016 slides](https://blog.selfshadow.com/publications/s2016-shading-course/activision/s2016_pbs_activision_occlusion.pdf) · [tech report](https://research.activision.com/publications/archives/practical-real-time-strategies-for-accurate-indirect-occlusion) |
| Driving Toward Reality: Physically Based Tone Mapping in Gran Turismo 7 (Yasutomi, Suzuki, Uchimura) | SIGGRAPH 2025 Physically Based Shading course | The tonemapper TI recommends | [PBS 2025 page](https://blog.selfshadow.com/publications/s2025-shading-course/) |

---

## 2. Phase by phase

The headings follow the companion document's order. Each subsection covers four things:
- which talks address the phase;
- what technique they use;
- what it cost, on what hardware;
- what the authors themselves admit is weak.

Reference-style links (e.g. [Nanite 2021][nanite21]) resolve to the slide decks listed in [§6](#6-link-index).

### 2.1 Frame structure and how studios profile

- **DOOM (2016) published a whole-frame budget.** On consoles at 1080p and 60 Hz, the frame was split roughly as follows ([idTech6 2016][idtech6]):

  | Pass | Cost |
  |---|---|
  | Shadow-map updates (cached) | ~3.0 ms |
  | Depth prepass | ~0.5 ms |
  | Clustered forward opaque pass (also writes a thin G-buffer) | ~6.5 ms |
  | Screen-space deferred passes (reflections, AO, fog composite) | ~2.0 ms |
  | Transparency | ~1.5 ms |
  | Post-processing on async compute, overlapped with shadows/prepass | ~2.5 ms |

  The authors present low-level tuning as a first-class part of the work:
  - limiting waves for async jobs saved up to ~1.5 ms;
  - register-count tuning saved ~0.7 ms;
  - scalarizing the cluster loop took the PS4 opaque pass from 8.9 ms to 6.2 ms.
- **DOOM Eternal (2020) keeps a fully forward frame at the same console resolutions** ([Doom Eternal 2020][doometernal]):
  - It adds GPU triangle culling and GPU geometry merging (up to 256 meshes per draw, up to ~5 ms of GPU savings in heavy scenes).
  - It keeps a depth prepass.
  - Light/decal binning by compute rasterization costs under 0.5 ms.
- **Callisto Protocol (2023)** is a modern AAA 30 fps budget ([Callisto 2023][callisto]):
  - Frame time sits at ~30–32.5 ms on Series X.
  - Async compute recovers ~2.35 ms and ~0.9 ms in two places.
  - The authors present the result as many content-specific optimizations rather than one big technique.
- **HypeHype (2023) shows the low end** ([HypeHype 2023][hypehype23]):
  - The target is 60 fps on phones.
  - The talk argues that plain CPU-side draw submission with tight data layout still beats GPU-driven approaches on mobile.
- **Tatarchuk's 2025 retrospective frames the context for everything below** ([Tatarchuk 2025][tat25]):
  - She says the current console generation has not produced the kind of headline visual leap earlier generations did.
  - She says AAA budgets are growing unsustainably.
  - She notes that most players still use 1080p displays, with 4K a small minority.
  - She describes the field as having drifted from the old "smoke and mirrors" craft toward brute-force generality.
  - *(Inference)* This is the course organizer voicing, in milder terms, part of TI's premise.

### 2.2 Clears and depth prepass

No Advances talk treats clears as a topic. Depth prepasses appear as a design decision inside larger talks:

| Talk | Prepass decision |
|---|---|
| [idTech6 2016][idtech6] | Keeps a ~0.5 ms depth prepass ahead of its forward pass. |
| [Doom Eternal 2020][doometernal] | Keeps a depth prepass and adds GPU occlusion and triangle culling on top. |
| [Uncharted 4 TAA 2016][ke16] | Lists a depth-only pass ahead of the G-buffer pass in its pipeline diagram. |
| [Unity HDRP 2018][hdrp] | Always runs a depth prepass for forward-rendered opaques; deferred can skip it. |
| [Drobot 2020 (software VRS)][drobotvrs] | The abstract names the prepass as one stage of CoD:MW's forward+ VRS pipeline. *(Deck not text-read; abstract only.)* |
| [Nanite 2021][nanite21] | Explicitly removes the need for a depth prepass. |

Nanite's reasoning is that a visibility buffer rasterizes each pixel's depth and triangle ID once. Material shading then runs once per visible pixel with no overdraw and no 2×2 quad waste. This is the opposite pole from TI's "cheap partial prepass, then raster" position. *(Inference: the 2021 slides compare against full deferred G-buffer overdraw, not against a tuned partial prepass.)*

### 2.3 Visibility, culling, GPU-driven rendering and visibility buffers

- **Light culling.** These talks optimize *light* culling for tiled/clustered renderers rather than abandoning clustering. *(Inference)* They nevertheless corroborate TI's view that naive clustered lighting has a real fixed cost.
  - **Drobot (2017)** has two parts ([Drobot 2017][drobot17]):
    - **Z-binning** cut the CoD:IW opaque pass from 9.0 to 7.65 ms (−15%) on PS4 at 1080p, and a Zombies scene from 5.7 to 4.6 ms.
    - **Rasterizing conservative light-proxy meshes** against hierarchical depth, using depth-bounds and stencil hardware (with an MSAA-target trick for finer coverage), cut whole frames from 16.5 to 15.6 ms in an open vista and from 17.5 to 14.4 ms in an occluded corridor.
    - *(Inference)* The second technique is close in spirit to the stencil light-volume approach TI prefers: the light's geometry is rasterized and depth-tested before any shading.
  - **Unity HDRP (2018)** says its tiled/clustered path has an entry cost of about 1 ms that barely changes between 1 and 10 lights, but scales well beyond that ([HDRP 2018][hdrp]).
  - **The Callisto Protocol (2023)** clips each light by its convex hull of planes before shading, saving ~2 ms ([Callisto 2023][callisto]).
- **GPU-driven geometry.**
  - **NVIDIA's mesh-shading talk (2019)** frames meshlets as the replacement for the index-buffer front end ([Mesh shading 2019][meshshading]):
    - Per-cluster frustum, backface and sub-pixel culling run in task shaders.
    - Meshlet data takes 25–50% less memory than index buffers in their CAD sample.
  - **DOOM Eternal** culls ~70% of submitted triangles on the GPU (≈3M in, ≈1M rasterized) ([Doom Eternal 2020][doometernal]).
- **Nanite's visibility buffer (2021)** ([Nanite 2021][nanite21]):
  - **Structure:**
    - Two-pass hierarchical-Z occlusion culling: draw what was visible last frame, build the HZB, then test the rest.
    - Clusters of 128 triangles in a DAG of simplified groups.
    - A software rasterizer for small triangles and the hardware rasterizer for large ones.
    - A material pass that turns the visibility buffer into the normal G-buffer.
  - **Cost:** on the console demos the authors give ~2.5 ms for culling plus rasterization and ~2 ms for the material pass at about 1400p internal, upscaled to 4K. They call this comfortably inside a 60 Hz budget.
  - **Weaknesses the authors list themselves:**
    - No per-triangle culling, and no use of the hardware HiZ.
    - Overdraw from overlapping clusters, which is worst for "aggregates" such as foliage and grass. They name this as one reason Nanite performs worse on that content.
    - Large triangles cost more overdraw.
    - Dependence on last frame's depth for occlusion, which they call one of the system's biggest weaknesses.
    - Prefiltering of aggregate geometry is left as future work.
- **The visibility buffer spreads beyond Epic:**
  - **Frostbite hair (2019)** uses a visibility-buffer-like pass for strands ([Frostbite hair 2019][hair19]).
  - **Indiana Jones (2025)** uses a multi-layer visibility buffer for hair ([Indiana Jones hair 2025][ijhair]).
  - **Hable (2024)** argues that a visibility buffer decouples shading rate from raster resolution, enabling variable-rate shading without hardware VRS ([Hable 2024][hable24]). *(Deck is PPTX and was not text-read; abstract only.)*
  - **CoD: MW4 (2026)** adds visibility-buffer shading to what the speaker describes as a primarily forward+ engine ([VRRT 2026][vrrt]).
  - *(Inference)* By 2026 the visibility buffer is a tool used selectively, not a wholesale replacement for forward or deferred.

### 2.4 Geometry and LOD

- **Nanite's continuous LOD** ([Nanite 2021][nanite21]):
  - Cluster groups are chosen so that the switch between LODs causes sub-pixel error.
  - The authors say outright that the remaining switching is hidden by temporal AA, which "does our work for us".
  - On disk, the *Lumen in the Land of Nanite* demo stored 433M source triangles in about 4.6 GB, about 5.6 bytes per triangle.
  - **Hable (2026)** later compares this with about 2.3 bytes per triangle for a dense-geometry format ([Hable 2026][hable26]).
- **Mobile Nanite-like pipeline (Tencent, 2024).** About 3 ms on a high-end phone and about 20 ms on a five-year-old low-end phone. This shows the approach scales down but with a steep floor ([Tencent 2024][nanomesh]).
- **Concurrent binary trees (adaptive terrain and subdivision).**
  - [CBT terrain 2021][cbt21]: 5.78 ms for the first version's passes on a mid-range GPU, later reported as ~14.5× faster after optimization.
  - [Catmull-Clark via CBT 2022][cc22]
  - [Intel CBTs 2024][cbt24]
  - *(Inference)* These are the course's counterpoint to Nanite: adaptive tessellation of compact base meshes rather than storing huge triangle counts.
- **CoD terrain (2023)** uses virtual texturing, with page decompression of ~1 ms on PS4 ([CoD terrain 2023][codterrain]).
- **Roblox SLIM (2026)** addresses scaling user-made worlds ([SLIM 2026][slim]).
- **Vegetation, God of War (2019).** Wind and interaction are driven by authored and simulated motion, with an artist-tool emphasis ([God of War 2019][gow]). *(PPTX not text-read; abstract only.)*

### 2.5 G-buffer, deferred versus forward

- **Deferred camp.**
  - **Uncharted 4 (2016)** ([Uncharted 4 deferred 2016][ramy]):
    - Rejected forward+ because its geometry passes were already expensive and a fat forward shader raised register pressure.
    - Went fully deferred with compact 16-bit G-buffer targets, plus an optional extra target only for fabric, hair and skin.
    - Tile classification with permutation shaders took the worst cutscene from 4.0 to 2.7 ms (−30%).
  - **Unity HDRP (2018)** supports both paths. It uses decal buffers ("DBuffer") so decals work in forward as well ([HDRP 2018][hdrp]).
  - **Substrate (2023)** makes the G-buffer adaptive, from 12 to 72 bytes per pixel depending on material complexity ([Substrate 2023][substrate]):
    - On PS5 at 1080p, simple materials cost about the same as the legacy path.
    - Cost grows roughly linearly with the number of material closures.
    - It allocates more memory.
- **Forward camp.**
  - **DOOM 2016 and Eternal** are clustered forward, with only a thin G-buffer for screen-space effects ([idTech6 2016][idtech6], [Doom Eternal 2020][doometernal]).
  - **Call of Duty** describes itself as primarily forward+ through MW4 ([VRRT 2026][vrrt]; [Drobot 2020][drobotvrs] abstract).
- **Water.**
  - **Far Cry 5** writes water into the G-buffer in a prepass so that screen-space reflections work on it ([Far Cry 5 2018][fc5]).
  - **DOOM Eternal** renders the water G-buffer at half horizontal resolution ([Doom Eternal 2020][doometernal]).
- *(Inference)* The course never settles forward versus deferred. Shipped 60 fps shooters (DOOM, CoD) lean forward. Cinematic third-person games (Uncharted, Unreal titles) lean deferred.

### 2.6 Direct lighting and BRDFs

- **Area lights.**
  - **LTC (2016)** made analytic polygonal area lights practical ([LTC 2016][ltc]).
  - **Decima (2017)** uses cheaper spherical area lights by bending the light vector ([Decima 2017][decima]).
  - **McAuley (2019)** discusses combining area lights with multiscattering BRDFs and the open problems that remain ([McAuley 2019][mcauley19]). *(PPTX not text-read; abstract only.)*
- **Diffuse models moving past Lambert:**

  | Talk | Diffuse model |
  |---|---|
  | [CoD WWII 2018][wwii] | Multiscattering diffuse with energy conservation and normal/gloss mipmapping |
  | [Substrate 2023][substrate] | Default diffuse built on Danny Chan's retroreflective model, not Lambert |
  | [Callisto 2023][callisto] | Lambert+GGX extended with diffuse Fresnel, retroreflection and a smoother terminator, validated against measured materials and photographs |

  *(Inference)* This direction agrees with TI's view that plain Lambert is inadequate.
- **Subsurface scattering.**
  - **Burley SSS (2018):** a screen-space version of Burley's normalized diffusion at ~1.16 ms on PS4 with 21 samples per pixel. It depends on TAA to clean up its noise ([Burley SSS 2018][burley]).
  - **NVIDIA (2025):** ReSTIR path-traced SSS at ~2.4 ms on an RTX 5090 at 1080p ([NVIDIA SSS 2025][nvsss]).
- **Stochastic many-light shading.**
  - **MegaLights (2025)** ([MegaLights 2025][megalights]):
    - Samples a few lights per pixel stochastically, about one ray-traced shadow test per pixel, with spatio-temporal blue noise.
    - A dedicated SVGF-style denoiser follows, and TSR cleans up residual noise.
    - On PS5 at 1080p, a scene with 941 shadowed area lights (20–80 affecting each pixel) costs about 5.5 ms in total.
    - **Known weaknesses the authors list:** ghosting/instability in fast motion with large or many lights; mismatches between the ray-tracing proxy geometry and the raster geometry; and a denoiser history they would prefer at output resolution but cannot afford. The directional sun still uses Virtual Shadow Maps.
  - **HypeHype (2025)** does a stochastic tile-based version for phones: ~0.66 ms, ~1.5 ms on a budget phone, also denoised by TAA ([HypeHype 2025][hypehype25]).

### 2.7 Shadows

- **Cached shadow atlases (DOOM 2016)** ([idTech6 2016][idtech6]):
  - One large atlas (8k×4k at 16 bits on consoles).
  - Static geometry is cached and only dynamic objects are re-rendered and composited on top.
  - The authors report trying Variance Shadow Maps and finding several artefacts. *(This refers to variance shadow maps, not Epic's later Virtual Shadow Maps.)*
- **Virtual Shadow Maps (Nanite 2021)** ([Nanite 2021][nanite21]):
  - Introduced as a 16k-resolution virtual shadow map per light, with page marking from visible pixels and caching of unchanged pages.
  - Built because Nanite's detail needs matching shadow resolution.
  - No performance numbers for VSM in isolation were given at Advances. Epic's own documentation covers that.
- **Ray-traced shadows.**
  - **Correct soft shadows (2018):** ratio estimators for noise-free-looking soft shadows from area lights ([Hill/McGuire 2018][softshadows]). *(PDF not obtained; abstract only.)*
  - **Callisto Protocol (2023)** ([Callisto 2023][callisto]):
    - Ships RT shadows on consoles.
    - Optimizing them saved ~37 ms in total in their worst case: tracing −85%, denoising −89%.
    - In their comparison table, RT adds roughly 1.7–4.3 ms over a raster shadow pass of 2.8–5.4 ms.
    - They conclude RT is approaching raster cost for their content.
  - **CoD: MW4 (2026)** ([VRRT 2026][vrrt]):
    - The speaker says earlier quarter-resolution RT shadows and AO were not even reliably better than shadow maps.
    - That motivated variable-rate ray tracing: more rays where temporal history is invalid, a fixed total ray budget, and temporal gradients to detect change.
- **Sun shadows in MegaLights still use VSM**, so even Epic's stochastic path keeps a shadow-map component for the directional light ([MegaLights 2025][megalights]).

### 2.8 Global illumination

The course's dominant topic. Four families appear.

**(a) Precomputed GI, done carefully**

- **Treyarch, Black Ops III (2016)** ([Treyarch GI 2016][treyarch]):
  - Lightmaps were replaced by volume textures in Valve-style "ambient cube" format, which needs only three samples per pixel with hardware trilinear filtering.
  - The volumes are filled by reprojecting existing reflection-probe captures rather than ray tracing every voxel. A naive per-voxel cubemap render was estimated at ~10 days.
  - Light leaking was solved by letting lighting artists place clip/attenuation boxes snapped to walls, not by an automatic heuristic.
- **Call of Duty, Infinite Warfare and Modern Warfare** ([CoD IW 2017][codiw], [CoD MW 2020][codmw20], [Activision GI 2021][atvi21]):
  - Precomputed volumetric probe lighting with ~100k probes per level (~60 MB).
  - Lookup cost 0.2–0.4 ms on async compute.
  - Slight temporal smoothing for fast-moving objects.
  - 2020 and 2021 refine compression and visibility-aware sampling. *(Those two decks are PPTX and were not text-read; abstracts only.)*
- **Far Cry 5 (2018)** bakes GI at several times of day and blends between them. This is valid only for the baked weather and day ([Far Cry 5 2018][fc5]).
- **Ghost of Tsushima (2021)** ([Ghost of Tsushima 2021][got]):
  - Sky-visibility spherical-harmonic probes in a tetrahedral mesh (~5000 probes, ~60 µs update on base PS4).
  - Reflection probes re-lit at runtime with traced shadows.
  - Fully dynamic time of day and weather without a per-pixel dynamic GI solver.
- **Neural Light Grid (Activision, 2024)** ([Neural Light Grid 2024][nlg]):
  - Machine learning is used offline to fit leak-free irradiance volumes.
  - Targets 60 Hz including mobile.
  - The author admits runtime cost is still "a bit too high" and some leaking remains.
- **Hemispherical lighting (Activision, 2024)** ([Roughton 2024][roughton]):
  - Refines baked lightmap representations.
  - Multiplies baked lighting by a runtime visibility cone derived from AO, citing the GTAO paper.

**(b) Dynamic caches with temporal accumulation**

- **Lumen (2021 radiance caching, 2022 full system)** ([Radiance Caching 2021][rc21], [Lumen 2022][lumen]):
  - **Structure:**
    - Software ray tracing against signed distance fields, or hardware RT where available.
    - A "surface cache" of lighting on mesh cards.
    - Screen-space probes placed with jitter and accumulated over frames.
    - A world-space radiance cache for distant lighting.
  - **Temporal filtering:**
    - Rejection is based on depth/normal rather than neighborhood clamping.
    - The authors say this makes it stable but slow to react to lighting changes, i.e. it ghosts.
  - **Reported costs.** All numbers are at 1080p internal upscaled with TSR. The High preset targets 60 fps, Epic targets 30 fps.

    | Scene | High | Epic |
    |---|---|---|
    | *Lumen in the Land of Nanite* (PS5) | 2.8 ms | 4.6 ms |
    | Lyra (PS5) | 4.3 ms | 8.7 ms |
    | *Matrix Awakens* (PS5, hardware RT) | 6.4 ms | 11.3 ms |

  - **Acknowledged trade-offs:**
    - Leaking versus over-occlusion.
    - Voxel cone tracing was rejected as too leaky.
    - Foliage quality and 60 fps quality are named as future work.
- **GIBS, Frostbite surfels (2021, shipped 2024)** ([GIBS 2021][gibs21], [GIBS shipped 2024][gibs24]):
  - **2021 version:** worst case ~7 ms on PS5. The 2024 talk says frankly that 60 fps Frostbite games do not have 6 ms to spare.
  - **Skate (Series X, 1440p native, 60 fps):** optimized from ~3.2 ms average and 4 ms peak to ~2.5 ms average and under 3 ms peak.
  - **College Football 25:** budget was 2 ms. GI is frozen during 60 Hz gameplay and only updated during 30 Hz sequences.
  - Volume sampling uses blue-noise dithering resolved by TAA.

**(c) Ray-traced GI shipped on consoles**

- **Assassin's Creed Shadows (2025)** ([AC Shadows 2025][acs]):
  - **Why it moved to RT:**
    - Baking no longer scaled. A full bake was extrapolated to 624 days and 1.9 TB.
    - The shipped bake was cut to 5 days and 10–15 GB, and remains the fallback on Series S and in performance modes.
  - **Runtime RT diffuse GI** traces at quarter resolution:

    | Platform | Cost |
    |---|---|
    | PS5 (1440p output) | ~7.1 ms serial / 4.6 ms with async |
    | PS5 Pro | 3.3 ms |
    | Series X | 5.0 ms |
    | RTX 4070 | 2.7 ms |

  - Quality modes run at 30 fps. Specular RT is PS5 Pro only, at ~3.8 ms.
- **DOOM: The Dark Ages, idTech8 (2025)** ([idTech8 GI 2025][idtech8]):
  - **Why it moved to RT:** DOOM Eternal's path-traced lightmaps took 4–10 hours and ~500 MB per level. Extrapolated to The Dark Ages, that meant 44–110 GB on disk and 27–68 days of bake turnaround.
  - **Replacement pipeline:**
    - A ray-traced world radiance cache plus irradiance volumes.
    - A 2-band SH final gather at reduced resolution.
    - A bilateral spatial denoise.
    - Upscaling, then the GI system's **own temporal filter** before the frame's TAA.
  - **Hotspot costs:**

    | Platform | Serial | With async |
    |---|---|---|
    | Series S (900p) | ~2.1 ms | 1.7 ms |
    | Series X (1440p) | ~1.9 ms | 1.4 ms |
    | PS5 (1440p) | ~2.05 ms | 1.55 ms |
    | PS5 Pro (1800p) | ~1.9 ms | 1.8 ms |
    | PC (4K) | ~1.7 ms | |

  - Stable 60 Hz or more on all platforms.
  - RT specular was cut on consoles (~2 ms); SSR plus probes are used instead.
  - Results: zero GI disk footprint and instant lighting feedback for artists.
- **CoD: MW4 (2026)** says its RT GI will be a hybrid with baked lighting. It reports that a path-tracing experiment gave too little visual uplift to keep ([VRRT 2026][vrrt]).

**(d) Path tracing and research**

- **Ray-tracing foundations.**
  - [Pharr 2018][pharr]: lessons from offline ray tracing. *(PDF not obtained; abstract only.)*
  - [Benyoub 2019][benyoub]:
    - About one sample per pixel per effect.
    - Ray binning saved ~2 ms; tracing at half resolution with a roughness cutoff.
    - Explicit warnings: RT is not the answer to everything, shadow maps remain a big advantage, and "more correct" does not automatically mean "prettier".
- **Ray tracing in open worlds.** Epic's Matrix Awakens talk covers building an RT scene for over 1.5M instances ([RT Open Worlds 2022][rtopen]). *(PPTX; abstract only.)*
- **Path-tracing research.**
  - [Turquin 2020][turquin], *(PPTX; abstract only)*.
  - [Cluster path tracing 2022][clusterpt]: remote rendering on server hardware.
  - [ORCA 2026][orca]: a radiance cache for path tracing that keeps no temporal history; all its data lives for one frame. *(PPTX; abstract only.)*

**Sky, atmosphere and clouds**

- **Nubis (2017)** ([Nubis 2017][nubis17]):
  - Horizon's raymarched clouds go from a naive 22 ms on PS4 to about 1.2 ms. The steps:
    1. LOD and step size → 8.1 ms
    2. Lighting only where density is non-zero → 3.3 ms
    3. Culling below the horizon → 1.8 ms
    4. Depth culling → 1.2 ms
  - The authors' ~2 ms budget depends on temporal reprojection: only part of the cloud image is re-marched each frame.
- **Nubis Evolved (2022)** renders detailed clouds at 1080p without temporal upscaling. It adds motion-aware reprojection for fast VFX clouds ([Nubis 2022][nubis22]).
- **Nubis³ (2023)** ([Nubis³ 2023][nubis23]):
  - Fly-through voxel clouds: ~4 ms in 30 Hz mode, ~2.1 ms in 40/60 Hz modes.
  - Traced at 960×540 or lower and reconstructed.
- **Red Dead Redemption 2 (2019)** covers atmosphere, fog and clouds ([RDR2 2019][rdr2]). *(PPTX; abstract only.)*
- **Ghost of Tsushima (2021)** ([Ghost of Tsushima 2021][got]):
  - Clouds in a 768² paraboloid texture, time-sliced over 60 frames.
  - Froxel haze (128×64×64) with its own temporal filter, ~0.5 ms async on base PS4.
- **Smolder, IOI (2026)** ([Smolder 2026][smolder]):
  - Volumetric effects for 007 First Light, designed with **no temporal filtering inside the system**. The author says temporally filtered volumetrics ghost because volumes lack motion vectors.
  - Per-pixel blue-noise jitter is still resolved by the frame's TAA/upscaler.
  - FSR 3 needed the reactive mask to avoid heavy ghosting. DLSS needed care to keep the noise strictly per-pixel. The upgraded PSSR worked out of the box.
  - Shipped on Series S, Steam Deck and low-end PC.

### 2.9 Ambient occlusion

- **No AO-specific talk ran at Advances in 2016–2026.** GTAO was presented in the 2016 *Physically Based Shading* course ([§1.1](#11-related-talks-outside-advances-20162026-for-context)):
  - ~0.5 ms on PS4 at 1080p.
  - Half resolution with temporal and spatial filtering.
  - Presented as closer to ray-traced ground truth than HBAO-class methods.
- **Within Advances, AO appears in passing:**
  - DOOM's deferred pass budget ([idTech6 2016][idtech6]).
  - Uncharted 4's list of effects that lean on TAA ([Uncharted 4 TAA 2016][ke16]).
  - Uncharted 4's bent-cone specular occlusion, described as costly, static-only and not physically based ([Uncharted 4 deferred 2016][ramy]).
  - Activision's 2024 cone-visibility multiply, which builds on GTAO ([Roughton 2024][roughton]).
  - MW4's admission that quarter-resolution RTAO was not reliably better than raster ([VRRT 2026][vrrt]).

### 2.10 Reflections

- **Pixel-projected reflections (2017)** ([PPR 2017][ppr]):
  - For flat reflectors only.
  - GTX 1070 at 4K: ~0.95 ms, against 20.6 ms for brute-force SSR and ~3.2 ms for hierarchical-Z SSR.
  - A classic special-case trick.
- **Far Cry 5** extends screen-space reflections to water via its water G-buffer prepass ([Far Cry 5 2018][fc5]).
- **Uncharted 4** uses planar reflections with their own motion vectors for TAA ([Uncharted 4 TAA 2016][ke16]).
- **Lumen** does reflections from the same surface cache, with hardware RT optional ([Lumen 2022][lumen]).
- **Callisto Protocol** ships RT reflections at 25–50% resolution depending on frame headroom ([Callisto 2023][callisto]).
- **Consoles cut RT specular** in both idTech8 and AC Shadows outside the PS5 Pro ([idTech8 2025][idtech8], [AC Shadows 2025][acs]).
- *(Context)* The Frostbite stochastic SSR talk is Advances **2015** ([§1.1](#11-related-talks-outside-advances-20162026-for-context)).

### 2.11 Anti-aliasing, TAA and upscaling

This is where the course record speaks most directly to TI.

- **Uncharted 4 TAA (2016)** ([Uncharted 4 TAA 2016][ke16]):
  - **Why TAA:** Naughty Dog chose it because it fixed *shader* aliasing that FXAA could not, without changing the art pipeline.
  - **Design:**
    - Builds on Karis 2014: Halton jitter, 3×3 min/max neighborhood clamp, and a blend weight adapted to contrast and motion.
    - Adds a sharpen pass because the result was "still a little blurry".
  - **Ghosting fix:** clamping failed in high-contrast areas such as grass, so artists tagged ghost-prone objects with stencil bits, and history was rejected across object boundaries.
  - **Cost on PS4 at 1080p:** main shader under 0.8 ms, plus 0.15 ms sharpen and 0.4 ms stencil dilation, plus motion-vector generation.
  - **Unsolved problems the speaker lists:**
    - Objects without motion vectors (particles, water flow).
    - Down-sampled or blurred inputs that TAA cannot converge.
    - SSR that would not work at half resolution under TAA.
    - TAA working better at higher frame rates.
  - **Dependent effects:** SSR, shadow blur, SSAO, near-camera transparency, LOD transitions and dithered hair transparency all came to rely on TAA. The materials talk adds that dithered hair "ghosts" when characters move fast ([UC4 materials 2016][jiang]).
- **Filmic SMAA (2016)** ([Filmic SMAA 2016][filmicsmaa]):
  - A morphological plus temporal solution engineered for 0.9–1.05 ms at 1080p.
  - Stated guiding principle: keep the image sharp. *(PPTX not text-read; abstract only.)*
  - This is the CoD/Black Ops III-era technique TI praises ("Filmic SMAA T2x").
- **AGAA (2016)** ([AGAA 2016][agaa]):
  - Aggregate G-buffer AA shades a few aggregates per pixel instead of every sample. 8× AGAA costs about as much as 4× SSAA.
  - The authors state plainly that TAA without real supersampling ghosts, flickers and over-blurs.
- **Decima (2017)** ([Decima 2017][decima]):
  - **Constraints:** Guerrilla wanted under 1 ms on PS4. SMAA cost up to ~2 ms on grass, three times its clear-sky cost. MSAA and analytic AA were rejected for cost and complexity.
  - **Shipped solution:** FXAA plus a **two-frame** temporal resolve that reuses only the previous frame's *raw* input rather than an accumulated history, plus sharpening, at ≤1 ms.
  - Alternating jitter gives an effective four-sample pattern.
  - **PS4 Pro:** a 2160p checkerboard "tangram" resolve.
- **Dynamic TAA (CoD:IW, 2017)** ([year page][s2017]):
  - Temporal upsampling turns dynamic resolution into dynamic *anti-aliasing*: AA quality drops under load while output resolution stays fixed.
  - It also adds a single-sample bicubic-quality resampling filter. *(No slides posted; abstract only.)*
- **CoD WWII (2018)** prefilters normals and gloss to reduce specular aliasing at the source ([CoD WWII 2018][wwii]).
- **DOOM (2016)** bakes Toksvig-style specular AA into its smoothness maps. Its TAA accumulates across dynamic-resolution changes ([idTech6 2016][idtech6]).
- **Software VRS (2020)** varies shading rate by image frequency in a forward+ renderer ([Drobot VRS 2020][drobotvrs]). *(Abstract only.)*
- **FSR 1 (2021)** ([FSR1 2021][fsr1]):
  - A purely spatial upscaler, so it adds no temporal artifacts of its own.
  - It needs well anti-aliased input, and adds RCAS sharpening.
- **Temporal upscaling as a dependency.**
  - Nanite's LOD, Lumen's probes, MegaLights' noise, Burley SSS and GIBS's dithering all name TAA or TSR as part of their reconstruction ([Nanite 2021][nanite21], [Lumen 2022][lumen], [MegaLights 2025][megalights], [Burley 2018][burley], [GIBS 2021][gibs21]).
  - Epic's numbers are all quoted at 1080p–1400p internal with temporal upscaling to 4K.
- **PSSR upgrade (2026)** ([PSSR 2026][pssr]):
  - **Launch version:** a network that predicted color directly. It over-generalized, suffered from 8-bit quantization and produced fringing.
  - **Upgrade:** predicts *filter kernels* and reinstates the classic closed-form TAA steps, which the speaker calls "reconstructive rather than generative".
  - **Gains:** better stability, lower GPU time and memory, and training cut from about four GPU-months to under a GPU-week.
  - **Admission:** classic TAAU was not designed for 3× upscaling.

### 2.12 Temporal dependency and noise

Every talk that introduced stochastic sampling acknowledged the temporal trade-off:

| Talk | Temporal trade-off acknowledged |
|---|---|
| [Lumen 2022][lumen] | Ghosting / slow response to lighting changes |
| [MegaLights 2025][megalights] | Fast-motion artifacts |
| [UC4 materials 2016][jiang] | Ghosting on dithered hair |
| [GIBS 2021][gibs21] | Relies on TAA to resolve dithering |
| [Smolder 2026][smolder] | Volumetrics ghost without motion vectors |

Counter-designs that keep temporal reuse local:
- idTech8 and Ghost of Tsushima give their stochastic systems **their own** temporal filters tuned for that signal ([idTech8 2025][idtech8], [GoT 2021][got]). This is what TI recommends.
- ORCA keeps no history at all ([ORCA 2026][orca]).
- VRRT spends extra rays exactly where history is invalid ([VRRT 2026][vrrt]).

### 2.13 Transparency, VFX, foliage and hair

- **Particles.**
  - DOOM's decoupled particle lighting atlas: ~0.1 ms typical, ~1 ms worst ([idTech6 2016][idtech6]).
  - Destiny's GPU particle architecture ([Destiny 2017][destiny]). *(PPTX; abstract only.)*
- **Order-independent transparency, AVBOIT (2025)** ([AVBOIT 2025][avboit]):
  - Tested on a 1080p PS5 case with ~17M pixels of overdraw.
  - Compares against dithered stochastic transparency (cheap but situational) and against moment- and weighted-blended OIT (visible artifacts).
  - Concludes the voxel approach is "good enough": faster than sorting, stable, and needing little content rework.
- **Hair.**
  - **Uncharted 4 (2016)** replaced most alpha-blended hair cards with TAA-resolved dither. They accepted ghosting and thickened strands to reduce it ([UC4 materials 2016][jiang]).
  - **Frostbite strand hair (2019)**, on PS4 at 900p ([Frostbite hair 2019][hair19]):
    - Long hair: 4.7 ms physics plus 4.5 ms render.
    - Short hair: 0.4 ms plus 1.9 ms.
  - **Unity Enemies (2022)** covers strand hair in a demo context ([Enemies 2022][enemies]).
  - **Indiana Jones (2025)** fits strand hair into ~2 ms worst case at 60 fps on every platform ([Indiana Jones hair 2025][ijhair]). Series S at 1080p, per stage: simulation 0.49 ms, skinning 0.17, culling 0.10, raster 0.61, shading 0.62, composite 0.40.
- **Water.**
  - [Uncharted 4 rapids 2016][rapids]
  - [Crest 2017][crest17] / [Crest 2019][crest19]
  - [Horizon Forbidden West water 2022][hfwwater]

### 2.14 Post-processing and tonemapping

- **Ghost of Tsushima (2021)** ([Ghost of Tsushima 2021][got]):
  - Exposure driven by illuminance.
  - Bilateral-grid local tonemapping in ~250 µs on PS4 at 1080p, blended with a wide Gaussian to avoid ringing.
  - A custom working color space and artist white balance.
  - A Purkinje shift for night scenes.
- **Far Cry 5 (2018)** shares an exposure-retargeting curve across Ubisoft projects and uses a Purkinje-inspired blue moonlight ([Far Cry 5 2018][fc5]).
- **Callisto Protocol (2023)** uses **the Gran Turismo tonemapper**, chosen for its linear mid-section, with a 17-zone exposure system ([Callisto 2023][callisto]).
- **Depth of field.** Epic's 2018 "Life of a Bokeh" covers UE 4.20's DOF ([Bokeh 2018][bokeh]). *(PPTX; abstract only.)*

### 2.15 Tools and workflow

- **Studios name iteration time as the reason to leave baking:**
  - AC Shadows' extrapolated 624-day bake ([AC Shadows 2025][acs]).
  - idTech8's 27–68-day extrapolation and "instant feedback" ([idTech8 2025][idtech8]).
  - Treyarch's complaint that lightmaps were invisible in the editor ([Treyarch GI 2016][treyarch]).
- **Shader authoring.**
  - [Serac 2024][serac]: Frostbite shader authoring.
  - [Substrate 2023][substrate]: Epic material authoring.
  - [TLOU2 tech art 2020][tlou2]: Naughty Dog tech art.
- **Test content.** Activision released the Caldera USD dataset ([Caldera 2024][caldera]).
- **User-generated content at scale** ([SLIM 2026][slim]).

---

## 3. How the consensus moved, 2016 → 2026

*(This whole section is my reading of the talks above. Each claim points to the talks it rests on.)*

1. **2016–2017: TAA becomes the default.**
   - In a single year Naughty Dog, Activision and Guerrilla all presented temporal AA as the answer to shader aliasing ([Uncharted 4 TAA][ke16], [Filmic SMAA][filmicsmaa], [Decima][decima]).
   - The three designs differed sharply:
     - Naughty Dog: accumulated history with artist stencil tags against ghosting.
     - Activision: morphological + temporal, sharpness first.
     - Guerrilla: a two-frame window with no long history.
   - The same year, the Uncharted talks already list effects being made cheaper by dithering and letting TAA resolve them ([Uncharted 4 TAA][ke16], [UC4 materials][jiang]). *(Inference)* Here begins what TI calls "temporal smear abuse".
2. **2016–2020: forward versus deferred stays split.**
   - Clustered forward: id ([idTech6][idtech6], [Doom Eternal][doometernal]) and CoD ([Drobot 2017][drobot17]).
   - Deferred: Naughty Dog ([Uncharted 4 deferred][ramy]).
   - Both: Unity ([HDRP][hdrp]).
   - The engineering energy goes into culling lights well (Z-binning, rasterized proxies, tile classification) rather than into a new architecture.
3. **2016–2021: precomputed lighting keeps improving and stays dominant in shipped 60 fps games** ([Treyarch][treyarch], [CoD IW][codiw], [Far Cry 5][fc5], [CoD MW][codmw20], [Activision 2021][atvi21], [Ghost of Tsushima][got]).
4. **2018–2019: ray tracing arrives, cautiously.**
   - Talks present it as a hybrid add-on with ~1 sample per pixel, denoising and explicit caveats ([Pharr][pharr], [Benyoub][benyoub], [Soft shadows][softshadows]).
5. **2020–2022: GPU-driven geometry and dynamic GI built on caches.**
   - Geometry: [Mesh shading][meshshading], [Doom Eternal][doometernal], [Nanite][nanite21].
   - GI: [Radiance caching][rc21], [Lumen][lumen], [GIBS][gibs21].
   - These systems state performance at sub-native resolution with temporal upscaling to 4K, and treat temporal accumulation as a core part of the algorithm. *(Inference)* This is the turning point TI objects to.
6. **2023–2025: ray-traced lighting ships on consoles, and the reason given is production, not image quality.**
   - Bake times and disk size are named outright as the motivation ([AC Shadows][acs], [idTech8][idtech8]).
   - Budgets tighten toward 2–3 ms for GI at 60 fps ([GIBS shipped][gibs24], [idTech8][idtech8]).
   - Stochastic direct lighting appears on both high end and mobile ([MegaLights][megalights], [HypeHype 2025][hypehype25]).
7. **2024–2026: ML and a partial swing back toward determinism.**
   - ML appears both offline ([Neural Light Grid][nlg]) and in reconstruction ([PSSR][pssr]).
   - Several recent talks explicitly try to reduce temporal dependence:
     - PSSR restores closed-form TAA steps and calls itself reconstructive, not generative.
     - VRRT spends rays where history fails ([VRRT][vrrt]).
     - Smolder keeps temporal filtering out of its own system ([Smolder][smolder]).
     - ORCA keeps no history at all ([ORCA][orca]).
   - The organizer herself observes diminishing visual returns and unsustainable budgets ([Tatarchuk 2025][tat25]).

---

## 4. Agreement and disagreement with Threat Interactive

TI's positions are summarized in [RENDERING-PHILOSOPHY.md](../RENDERING-PHILOSOPHY.md); timestamps below link to his videos. This section separates four kinds of statement:
- **(R)** what the original authors reported;
- **(TI)** his characterization;
- **(A)** where the record agrees with him;
- **(D)** where it complicates his claim.

### 4.1 Origins of what he criticizes

**Karis TAA (Advances 2014), the "Karis gimped standard"**
- **(R)** The abstract presents UE4's TAA as pure temporal supersampling with no spatial edge detection and no MSAA requirement. It is made robust with "a great number of tricks and filters" for HDR, ghosting, translucency and flicker ([2014 page][s2014]).
- **(R)** Naughty Dog's 2016 recap of the UE4 method says the blend weight was raised in low-contrast areas and lowered for sub-pixel motion. They still found the result blurry and added a sharpen pass. Clamp-based rejection failed on grass and high-contrast surfaces, and they had to add artist-tagged stencil rejection ([Uncharted 4 TAA][ke16]).
- **(TI)** It is an accumulation-based design whose ghosting and blur became the industry default. He says Karis rejected velocity weighting [▶ 1:36:02](https://youtu.be/SnNm7rSSvlg?t=5762), [▶ 6:17](https://youtu.be/5lDkHQ1bxG0?t=377).
- **(A)** The 2016 TAA talks independently list the problems he describes: blur needing sharpening, ghosting that defeats the neighborhood clamp, objects without motion vectors, and effects that break under TAA ([Uncharted 4 TAA][ke16], [AGAA][agaa]).
- **(D)** The 2014 deck itself was not text-read here, so the velocity-weighting claim is **unverified** from primary material. Naughty Dog's recap suggests the UE4 weight did depend on motion in some form.

**Nanite (2021), "fundamentally anti-performance"**
- **(R)** Epic quotes about 4.5 ms (cull + raster + material) at ~1400p upscaled to 4K on the demo console path, and calls it well within 60 Hz ([Nanite][nanite21]).
- **(R) Weaknesses Epic names itself:**
  - no hardware HiZ and no per-triangle culling;
  - overdraw from overlapping clusters, especially in foliage "aggregates", which Epic says is one reason those perform worse;
  - reliance on last frame's depth;
  - LOD transitions that TAA hides.
- **(TI)** Nanite has no hardware Z-test. Hidden geometry costs nearly as much as visible geometry, and a test scene ran 50% faster without it ([companion doc §5](../RENDERING-PHILOSOPHY.md)).
- **(A)** His foliage, overdraw and TAA-dependence points match Epic's own caveats closely.
- **(D)** Epic's design target was film-quality asset density with no manual LODs. Its reported numbers were at an upscaled resolution and on authored-for-Nanite content, not on traditional LOD-ed scenes. Both sides are measuring different things. *(Inference)* No Advances talk measured a tuned traditional LOD pipeline against Nanite on the same content, so neither side's headline number settles it.

**Lumen (2021/2022), "fundamentally broken"**
- **(R)** On PS5 at 1080p+TSR, the High preset costs 2.8–4.3 ms in the two non-HWRT scenes; Epic reaches 4.6–8.7 ms ([Lumen][lumen]).
- **(R)** Epic acknowledges slow reaction to lighting changes (ghosting), leaking versus over-occlusion, and foliage quality as open problems.
- **(TI)** It smears and flickers and is unusable without TAA, at ~3.4–3.8 ms [▶ 9:32](https://youtu.be/6Ov9GhEV3eE?t=572), [▶ 1:13](https://youtu.be/Ls4QS3F8rJU?t=73).
- **(A)** His cost range sits inside Epic's own High-preset range, though on different hardware. The temporal lag is admitted.
- **(D)** Epic's design goal was fully dynamic lighting with no bake, for which no ~2 ms precomputed method is a substitute. Whether a game *needs* that is exactly what TI disputes.
- *(Inference)* Other studios that did need dynamic GI built cheaper variants: GIBS at 2.5 ms, idTech8 at ~1.4–2.1 ms. That supports TI's claim that Lumen's cost is not inevitable, without supporting a return to static baking.

**Virtual Shadow Maps (2021), "a no-go"**
- **(R)** Introduced inside the Nanite talk as the shadow counterpart to Nanite detail, using page caching. No standalone cost was given at Advances ([Nanite][nanite21]).
- **(TI)** VSM depends on Nanite and on TAA for noise-based softening [▶ 17:07](https://youtu.be/Q0yfz8GO9ic?t=1027).
- **(A)** Epic's own MegaLights still falls back to VSM for the sun ([MegaLights][megalights]). DOOM 2016 reported artefacts with the different "variance" shadow maps it tried ([idTech6][idtech6]). *(This is a different technique; it is only weak support.)*
- **(D)** The Advances record has too little VSM data to confirm or refute his measurements.

**TSR, MegaLights and stochastic lighting**
- **(R)** MegaLights openly sends some residual noise to TSR. It lists fast-motion artifacts and a too-cheap denoiser history as limitations, at ~5.5 ms for a 941-light scene ([MegaLights][megalights]).
- **(R)** GIBS (2021), Burley SSS and HypeHype also rely on TAA to finish their dithering or denoising ([GIBS][gibs21], [Burley][burley], [HypeHype 2025][hypehype25]).
- **(R)** No Advances talk presents TSR itself. Its costs are Epic documentation, not course material.
- **(TI)** Effects should carry their own temporal component and never lean on a frame-wide resolver ([companion doc §14](../RENDERING-PHILOSOPHY.md)).
- **(A)** This is the clearest agreement in the record:
  - the authors describe the dependency in the same terms he does;
  - studios that avoided it (idTech8's own GI temporal filter, Ghost of Tsushima's own haze filter, Smolder's filter-free design) present that as a deliberate quality choice;
  - Smolder's author describes temporally filtered volumetrics ghosting from missing motion vectors.
- **(D)** Even those studios still finish with a frame-wide TAA, DLSS or PSSR pass. Smolder explicitly needed the upscaler's reactive mask. *(Inference)* "No reliance on TAA" in the industry today means "tolerant of TAA", not "independent of it".

### 4.2 Origins of what he praises

**Decima's two-frame TAA (2017)**
- **(R)** It is praised for good reason: under 1 ms on PS4, using only the previous raw frame and no long history ([Decima][decima]).
- **(D)** Guerrilla's reasons cut against other parts of his stack:
  - they *rejected* MSAA and analytic AA for cost and complexity;
  - they found SMAA too expensive on foliage (~2 ms);
  - they paired the resolve with FXAA and a sharpener.
- *(Inference)* His MSAA+SMAA+two-frame recipe borrows Decima's temporal window, not its overall AA choice.

**Filmic SMAA / CoD (2016), "SMAA T2x"**
- **(R)** 0.9–1.05 ms at 1080p with sharpness as the stated priority ([Filmic SMAA][filmicsmaa]).
- **(A)** This is consistent with his praise of Black Ops III [▶ video](https://youtu.be/cugr_pRlRt0).
- **(D)** The same research line produced Dynamic TAA in CoD:IW, which trades AA quality for load ([2017][s2017]). Later CoD talks report temporal reconstruction as standard ([VRRT][vrrt]).

**Static shadow caching (DOOM / CoD) and stenciled lights**
- **(R)** DOOM's cached atlas and Drobot's rasterized light proxies are on record with measured savings ([idTech6][idtech6], [Drobot 2017][drobot17]). Callisto's light hull clipping saved ~2 ms ([Callisto][callisto]).
- **(A)** These match his recommendations closely.
- **(D)** The same talks still run *clustered* lighting with that culling layered on top, while he measures clustered lighting as slower per light-pixel. HDRP's admission of a fixed ~1 ms entry cost supports him for low light counts only ([HDRP][hdrp]).

**Callisto Protocol (2023): extended BRDF and GT tonemapper**
- **(R)** Jimenez and Petersen built a measured extension of Lambert+GGX and chose the GT curve for its linear section ([Callisto][callisto]).
- **(A)** This matches his BRDF and tonemapping recommendations.
- **(D)** The same game ran at 30 fps on Series X with heavy RT shadows and reflections. Its authors conclude RT is near raster cost for their content. Their RT-versus-raster table shows RT adding 1.7–4.3 ms on top.

**Ghost of Tsushima (2021): probe GI with dynamic relighting**
- **(R)** Sky-visibility SH probes, re-lit reflection probes with traced shadows, a separately filtered froxel haze, and local tonemapping, all at microsecond-to-sub-ms costs on base PS4 ([Ghost of Tsushima][got]).
- **(A)** This is about the best support in the course for his "baked + relit, ≤2 ms, noiseless" GI philosophy.

**Call of Duty precomputed lighting and the VRRT findings**
- **(R)** The CoD line keeps investing in high-quality precomputed probe lighting ([IW][codiw], [MW][codmw20], [2021][atvi21], [Neural Light Grid][nlg]).
- **(R)** MW4 reports that quarter-res RT shadows/AO were not reliably better than shadow maps, and that path tracing added little visual uplift ([VRRT][vrrt]).
- **(A)** This strongly matches his skepticism toward low-resolution RT.
- **(D)** The same talk still moves to RT, hybrid with baked lighting, and spends effort making it temporally robust rather than removing it.

**DOOM: The Dark Ages / idTech8 (2025)**
- **(TI)** He lists id among studios doing "damage control" for the game's mandatory RT [▶ 53:04](https://youtu.be/SnNm7rSSvlg?t=3184).
- **(R)** idTech8's GI costs ~1.4–2.1 ms across consoles at 60 Hz or more. It has its own temporal filter. RT specular was dropped on consoles for budget ([idTech8][idtech8]).
- **(D)** On cost and temporal hygiene, this talk meets his own stated targets: ≤2 ms, effect-local temporal filtering, 60 fps on Series S. The motivation given was production (no 27–68-day bakes, no 44–110 GB of lightmaps), not visual fashion.
- **(A)** His underlying objection, that RT was made *mandatory* on hardware without good RT, is a product decision the talk does not address.

**GTAO (PBS course 2016, cited at Advances 2024)**
- **(R)** 0.5 ms on PS4 at half resolution with temporal + spatial filtering ([§1.1](#11-related-talks-outside-advances-20162026-for-context)). Activision still builds on it in 2024 ([Roughton][roughton]).
- **(TI)** GTAO is overrated, halos, and its ground truth is screen-space only [▶ video](https://youtu.be/N6sLJhI_Fmg).
- **(D)** Its authors framed it as a fast, near-ray-traced approximation and *did* use temporal filtering. Both points sit awkwardly with his position. The halo criticism is not addressed in the Advances record.

**Radiance cascades**
- These are not an Advances talk. He finds them acceptable if their gaps (AO, indirect shadows, rough specular) are filled [▶ 12:30](https://youtu.be/6Ov9GhEV3eE?t=750).

### 4.3 Net assessment *(Inference)*

**Where the record supports TI.** The authors of the systems he attacks did publish the weaknesses he talks about:
- Nanite's foliage/overdraw and TAA-hidden LOD;
- Lumen's lag and leaking;
- MegaLights' TSR dependence;
- Uncharted 4's ghosting;
- GIBS's original 6–7 ms.

The later studio talks (GIBS shipped, idTech8, CoD) moved toward smaller budgets and effect-local temporal filtering, close to what he asks for.

**Where TI omits context.** His framing often leaves out the authors' stated goals and conditions:
- **Goals:** dynamic time of day, no bakes, film-asset density, and production schedules. Studios name iteration time and disk size as the main reasons for RT GI.
- **Measurement conditions:** sub-native internal resolution with temporal upscaling.
- **Studios he praises:** Decima rejected MSAA, Callisto shipped heavy RT at 30 fps, and CoD still moves to RT.

---

## 5. Coverage and caveats

- **Read in full or text-searched (slides + notes).**
  - All PDFs listed in §1 except the two below, plus the PPTX decks for:
    - Uncharted 4 deferred lighting
    - AGAA
    - Uncharted 4 rapids
    - idTech6
    - Treyarch GI
    - Uncharted 4 TAA
    - UC4 materials
    - Mesh shading
    - Nubis 2017
  - Ghost of Tsushima was read from its HTML version.
- **Abstract only.** Their PPTX decks are 35–240 MB and could not be extracted within this session:
  - Filmic SMAA
  - Crest 2017/2019
  - Destiny particles
  - Bokeh
  - McAuley 2019
  - God of War
  - RDR2
  - Drobot VRS
  - Turquin
  - Sloan/Silvennoinen 2020
  - TLOU2 tech art
  - Silvennoinen 2021
  - Radiance Caching 2021
  - RT Open Worlds
  - Serac
  - Caldera
  - Hable 2024
  - ORCA 2026
- **Not obtained:**
  - Pharr 2018 and Hill/McGuire 2018 PDFs (downloads did not complete); abstracts used.
  - CoD:IW Dynamic TAA 2017: no materials were ever posted.
  - Unity *Enemies* 2022 PDF: incomplete download; abstract used.
- **Not Advances talks** (so not covered beyond context): Virtual Shadow Maps and TSR documentation, Days Gone, Bend's screen-space shadows, radiance cascades, GT7 tonemapping, GTAO.
- **Costs are as reported.** Hardware and resolution differ from TI's RTX 3060/1080p testing. Treat cross-document comparisons as orders of magnitude only.

---

## 6. Link index

[s2014]: https://advances.realtimerendering.com/s2014/index.html
[s2017]: https://advances.realtimerendering.com/s2017/index.html
[treyarch]: https://advances.realtimerendering.com/s2016/Volumetric%20Global%20Illumination%20at%20Treyarch.pptx
[ramy]: https://advances.realtimerendering.com/s2016/s16_ramy_final.pptx
[ltc]: https://advances.realtimerendering.com/s2016/s2016_ltc_rnd.pdf
[rapids]: https://advances.realtimerendering.com/s2016/Rendering%20rapids%20in%20Uncharted%204.pptx
[agaa]: https://advances.realtimerendering.com/s2016/AGAA_UE4_SG2016_6.pdf
[idtech6]: https://advances.realtimerendering.com/s2016/Siggraph2016_idTech6.pdf
[ke16]: https://advances.realtimerendering.com/s2016/s16_Ke.pptx
[filmicsmaa]: https://advances.realtimerendering.com/s2016/Filmic%20SMAA%20v7.pptx
[jiang]: https://advances.realtimerendering.com/s2016/The%20Process%20of%20Creating%20Volumetric-based%20Materials%20in%20Uncharted%204.pptx
[nubis17]: https://advances.realtimerendering.com/s2017/Nubis%20-%20Authoring%20Realtime%20Volumetric%20Cloudscapes%20with%20the%20Decima%20Engine%20-%20Final%20.pdf
[crest17]: https://advances.realtimerendering.com/s2017/Ocean_SIGGRAPH17_Final.pptx
[codiw]: https://advances.realtimerendering.com/s2017/Precomputed%20Lighting%20in%20CoD%20IW_20_PPS.pdf
[destiny]: https://advances.realtimerendering.com/s2017/Destiny_Particle_Architecture_Siggraph_Advances_2017.pptx
[decima]: https://advances.realtimerendering.com/s2017/DecimaSiggraph2017.pdf
[ppr]: https://advances.realtimerendering.com/s2017/PixelProjectedReflectionsAC_v_1.92_withNotes.pdf
[drobot17]: https://advances.realtimerendering.com/s2017/2017_Sig_Improved_Culling_final.pdf
[fc5]: https://advances.realtimerendering.com/s2018/The%20Challenges%20of%20Rendering%20an%20Open%20World%20in%20Far%20Cry%205%20%28With%20Notes%29.pdf
[wwii]: https://advances.realtimerendering.com/s2018/MaterialAdvancesInWWII.pdf
[bokeh]: https://advances.realtimerendering.com/s2018/2018-08-13-SIGGRAPH-A-Life-of-a-Bokeh.pptx
[hdrp]: https://advances.realtimerendering.com/s2018/Siggraph%202018%20HDRP%20talk_with%20notes.pdf
[burley]: https://advances.realtimerendering.com/s2018/Efficient%20screen%20space%20subsurface%20scattering%20Siggraph%202018.pdf
[pharr]: https://advances.realtimerendering.com/s2018/Pharr%20-%20Advances%20in%20RTR%20-%20Real-time%20Ray%20Tracing.pdf
[softshadows]: https://advances.realtimerendering.com/s2018/s2018_real_time_correct_soft_shadows.pdf
[mcauley19]: https://advances.realtimerendering.com/s2019/A%20Journey%20Through%20Implementing%20Multiscattering%20BRDFs%20and%20Area%20Lights.pptx
[benyoub]: https://advances.realtimerendering.com/s2019/Benyoub-DXR%20Ray%20tracing-%20SIGGRAPH2019-final.pdf
[hair19]: https://advances.realtimerendering.com/s2019/hair_presentation_final.pdf
[meshshading]: https://advances.realtimerendering.com/s2019/Mesh_shading_SIG2019.pptx
[gow]: https://advances.realtimerendering.com/s2019/Feeley-Advances_in_RTR-Interactive_Wind_in_God_of_War-web.pptx
[crest19]: https://advances.realtimerendering.com/s2019/CrestSIGGRAPH2019-Final-for_web.pptx
[rdr2]: https://advances.realtimerendering.com/s2019/slides_public_release.pptx
[drobotvrs]: https://advances.realtimerendering.com/s2020/Drobot-SIGGRAPH_2020_VRS_Final.pptx
[doometernal]: https://advances.realtimerendering.com/s2020/RenderingDoomEternal.pdf
[turquin]: https://advances.realtimerendering.com/s2020/Turquin%20-%20From%20Ray%20to%20Path%20Tracing%20-%20SIGGRAPH%202020%20Presentation.pptx
[codmw20]: https://advances.realtimerendering.com/s2020/Sloan-Sig20_V20_crop.pptx
[tlou2]: https://advances.realtimerendering.com/s2020/NaughtyDog_TechArt_TLOU2-final.pptx
[fsr1]: https://advances.realtimerendering.com/s2021/Unity%20AMD%20FSR%20-%20SIGGRAPH%202021.pdf
[cbt21]: https://advances.realtimerendering.com/s2021/Siggraph21%20Terrain%20Tessellation.pdf
[nanite21]: https://advances.realtimerendering.com/s2021/Karis_Nanite_SIGGRAPH_Advances_2021_final.pdf
[atvi21]: https://advances.realtimerendering.com/s2021/Silvennoinen%20-%20SIGGRAPH%202021%20Advances_slim.pptx
[got]: https://advances.realtimerendering.com/s2021/jpatry_advances2021/index.html
[rc21]: https://advances.realtimerendering.com/s2021/Radiance%20Caching%20for%20real-time%20Global%20Illumination%20%28SIGGRAPH%202021%29.pptx
[gibs21]: https://advances.realtimerendering.com/s2021/SIGGRAPH%20Advances%202021%20-%20Surfel%20GI.pdf
[cc22]: https://advances.realtimerendering.com/s2022/LebCatmullClark.pdf
[lumen]: https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Lumen-Wright%20et%20al.pdf
[rtopen]: https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-RayTracingOpenWorlds-NetzelCosta.pptx
[nubis22]: https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-NubisEvolved-NoVideos.pdf
[enemies]: https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Enemies-Ciardi%20et%20al.pdf
[clusterpt]: https://advances.realtimerendering.com/s2022/cluster_advances_final.pdf
[hfwwater]: https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Water-Malan.pdf
[hypehype23]: https://advances.realtimerendering.com/s2023/AaltonenHypeHypeAdvances2023.pdf
[nubis23]: https://advances.realtimerendering.com/s2023/Nubis%20Cubed%20%28Advances%202023%29.pdf
[codterrain]: https://advances.realtimerendering.com/s2023/Etienne%28ATVI%29-Large%20Scale%20Terrain%20Rendering%20with%20notes%20%28Advances%202023%29.pdf
[substrate]: https://advances.realtimerendering.com/s2023/2023%20Siggraph%20-%20Substrate.pdf
[callisto]: https://advances.realtimerendering.com/s2023/SIGGRAPH2023-Advances-The-Rendering-of-The-Callisto-Protocol-JimenezPetersen.pdf
[nlg]: https://advances.realtimerendering.com/s2024/content/Iwanicki/Advances_SIGGRAPH_2024_Neural_LightGrid.pdf
[nanomesh]: https://advances.realtimerendering.com/s2024/content/Cao-NanoMesh/AdavanceRealtimeRendering_NanoMesh0810.pdf
[serac]: https://advances.realtimerendering.com/s2024/content/EA-Serac/Flexible%20and%20Extensible%20Shader%20Authoring%20in%20Frostbite%20with%20Serac-SIGGRAPH2024Advances_8.2.2024.pptx
[caldera]: https://advances.realtimerendering.com/s2024/content/Vance/Advances_2024_Caldera_Atvi_new_template.pptx
[hable24]: https://advances.realtimerendering.com/s2024/content/Hable/Advances_SIGGRAPH_2024_VisibilityVRS-SIGGRAPH_Advances_2024.pptx
[gibs24]: https://advances.realtimerendering.com/s2024/content/EA-GIBS2/Apers_Advances-s2024_Shipping-Dynamic-GI.pdf
[roughton]: https://advances.realtimerendering.com/s2024/content/Roughton/SIGGRAPH%20Advances%202024%20-%20Hemispheres%20Presentation%20Notes.pdf
[cbt24]: https://advances.realtimerendering.com/s2024/content/Intel/large_scale_cbt_slides_siggraph_advances_2024.pdf
[tat25]: https://advances.realtimerendering.com/s2025/content/Advances_s2025_Tatarchuk_partI.pdf
[avboit]: https://advances.realtimerendering.com/s2025/content/AVBOIT_SIG2025_MDROBOT-final.pdf
[acs]: https://advances.realtimerendering.com/s2025/content/Advances%202025%20-%20Raytracing%20the%20world%20of%20Assassin%27s%20Creed%20Shadows.pdf
[ijhair]: https://advances.realtimerendering.com/s2025/content/Strand%20Hair%20in%20IJGC%20-%20Final%20Slides%20%28Post-Conference%29.pdf
[idtech8]: https://advances.realtimerendering.com/s2025/content/SOUSA_SIGGRAPH_2025_Final.pdf
[hypehype25]: https://advances.realtimerendering.com/s2025/content/s2025_stb_lighting_v1.1_notes.pdf
[nvsss]: https://advances.realtimerendering.com/s2025/content/sss-siggraph-2025-advances-published.pdf
[megalights]: https://advances.realtimerendering.com/s2025/content/MegaLights_Stochastic_Direct_Lighting_2025.pdf
[orca]: https://advances.realtimerendering.com/s2026/content/ORCA%20Siggraph%20r3.4_%20Advances.pptx
[pssr]: https://advances.realtimerendering.com/s2026/content/siggraph2026_advances_dcraig_v1_0_publish.pdf
[vrrt]: https://advances.realtimerendering.com/s2026/content/SIGGRAPH2026%20-%20Micha%C5%82%20Olejnik%20-%20Variable%20Rate%20Ray%20Tracing%20in%20COD%20MW4.pdf
[smolder]: https://advances.realtimerendering.com/s2026/content/AlexanderMueller_Smolder_Siggraph26.pdf
[slim]: https://advances.realtimerendering.com/s2026/content/SMAK_SIG26_SLIM-Scaling_User-Generated_3D_Worlds_on_Roblox_8_Aug_2026.pdf
[hable26]: https://advances.realtimerendering.com/s2026/content/Adaptive%20Tessellation%20and%20Subdivision_7.pdf
