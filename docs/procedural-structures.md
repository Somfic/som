# Procedural structures: what there is, and where it goes next (2026-12-15)

What builds the castle in `example/level` today, and the larger steps written down for later: masonry drawn as it
is shaded, building the castle while compiling, and the details and plans not made yet. The pieces are
`packages/structure` (structures, details, crests, gaps, weathering, the sweep), `packages/rndr/gbuffer` (looks),
`packages/castle/castle.som` (the castle's plan, walls and towers) and `packages/castle/castle_design.som` (the level's
castle: its plan, its palette and every detail it has).

## What there is

- **Structures and sites.** A profile swept round an outline (`Scene::build`). A detail is made on four kinds of site:
  flat faces (`Facet`, asked of each place a `Pattern` gives as a `Spot`), corners (`Corner`), ways through (`Gap`, from
  the ground or from a sill) and tops (`Crest`, a walk, a parapet's top, a tower's roof). Each is told what is round it:
  what is in front and behind, whether it looks out of the whole castle (`exposed`), how far a gate is (`to_gap`), and how
  damaged it is (`Scene::damage`).
- **Phases.** A detail is made in a phase (`Detail::phase`): what takes up space first (`Claim`: buttresses, lean-tos,
  garderobes, bartizans, spurs, chimneys, each a `Solid`), then holes (`Cut`), then the rest (`Dress`). The order a
  program lists its details in doesn't matter.
- **Randomness.** Everything drawn at random is drawn from a seed (`Built::seed`, `seeded`), each thing with its own
  salt (`structure/salts.som`).
- **Looks.** A material can be drawn with a fragment shader the program writes (`gbuffer::Look`, `Game::look`,
  `model::Material::look`). Each corner of a mesh can tell it four numbers (`model::Mesh::contexts`); the structure
  package tells how far under a hole, across from it, below the top of the face, and from the middle of a walk
  (`Shade::told`). The level's stone is weathered this way, per pixel, by the same function that runs on the CPU
  (`weathered`).

## A library of materials

`packages/materials` is what things are made of, for any scene: one file per material (`coursed_stone`, `rubble`,
`dressed_stone`, `plinth`, `limestone`, `mortar`, `timber`, `iron`, `cloth`, `slate`, `cobbles`), each its pictures, its
look, how it is laid and what fills its seams. A scene puts them in a `Kit` with which faces are of each, and
`Kit::palette` makes their looks for the renderer and the palette a structure is built with. The looks are generic
fragment shaders (`weathered<W>`, `laid_weathered<T, W>`), weathered as the scene's `Weather` says: `Aged`, `Clean`, or
its own (the castle's is aged, and sooted where it was breached). Each material's pictures are
painted as the program starts (`painting::Painter`: what each pixel is, from noise that tiles), each painter once
however many materials use it, so a material needs no files. In folders: `patterns` (where the pieces of a surface are),
`painting` (what a piece looks like), `looks` (the two put together, and weathered), `library` (the materials) and `kit`
(Material and Kit).

## Patterns: surfaces covered in pieces

`materials::patterns` (`packages/materials/patterns`) works out what covers a surface from where a place on it is, with no picture to
repeat. It is arithmetic alone, so the same function runs on the CPU (tested there) and in a fragment shader.

- **`Pattern`** says which piece covers a `Place`, which is where the place is plus how far it is from the surface's
  `Edges` (start and end of its side, bottom, top). The piece says which one it is, where in it the place is in its own
  way (a board's grain), how big it is, how far the place is from its edge, and how wide the seam there is.
- **Numbers**: a material tells its look sixteen numbers (`Numbers`): fifteen for laying it, the last the metres its
  pictures cover. Each kind says how many it takes (`count`) and reads and writes them from an offset (`tell`, `told`),
  so kinds laid in one another each have their own. `laid(&pattern, metres)` makes them for a material.
- **One file per kind**: `ashlar.som` (stones in courses, each course its own height and each stone its own length),
  `planks.som` (boards along their grain, laid along a surface or up it), `rubble.som` (stones of no set shape, each the
  many-sided piece nearest a point of its own).
- **Rims**: a `Rim` is a band of pieces of its own along an edge (`quoins.som`: long and short stones in turn up a
  corner, the other way round on its other side). `Rimmed { inner, rim, along }` lays a rim along the sides, the bottom
  or the top of a surface and the inner pattern past it, and is a `Pattern` itself, so rims nest: quoins up the corners
  and a plinth along the bottom is a `Rimmed` in a `Rimmed`.
- **The look** is one generic helper in the library, `materials::looks::tiled<T: Pattern>(p, draw, edges)`: the material's own
  pictures read in each piece from a place of its own, each piece its own shade, its edge rounded over (the bumps bent,
  less light in), and the seams filled with the material's seam picture (`model::Material::seam`) or darkened. Far off,
  where a pixel covers as much as a seam is wide, the seams and edges fade to their average. The renderer and
  structures know nothing of patterns: the library reads the edges a structure tells (`materials::looks::edges`). A look is one line, with anything of its own after (the castle
  weathers it): `materials::looks::tiled<Rimmed<Ashlar, Quoins>>(p, d, materials::looks::edges(p.context_more))`.
- **Where the edges come from**: each corner of a structure's upright face tells how far it is from the start and end
  of its side, where the outline turns sharply there (`EDGE_TURN`: a square tower's corners, not a round one's sides),
  above its bottom and below its top (`model::Mesh::contexts_more`, `gbuffer::Passed::context_more`);
  `materials::looks::edges` reads them.
- **Per material**: which look, its numbers and its seam picture (`structure::Palette::give_look`, `tell_look`,
  `give_seam`). Where a place is on a structure's surface comes from its second coordinates, which a structure gives in
  metres (`model::Mesh::uvs1`), and from how high it is, so courses are level across walls and towers.
- **In the level**: the walls' coursed stone is `Ashlar` with `Quoins` up its sharp corners, and their insides `Rubble`, each filled with a plain stone face
  (`testlevel`'s `stone_face`, a stone's surface with no joints) and pointed with the mortar's picture.

What is next:

1. **More kinds**: `brick.som` (a bond of headers and stretchers), `sheets.som` (overlapping sheets turned a little,
   newspapers over a window, posters, shingles: the top one where they overlap), `hexagons.som`, `herringbone.som`,
   `flagstones.som` and `cobbles.som` (`rubble`'s way, flat), and planks with their own grain picture.
   More rims: a border round a sheet or a panel's frame, a worn or darker band at the foot of a wall (the third edge
   number, above the bottom, is told but not used yet), drawn jambs round openings (the cuts' edges are not told yet),
   and a course of long stones under a top.
2. **Depth in the joints**: the joints are shaded as sunk but parallax doesn't see them; the height the parallax loop
   reads could be the piece's own (higher to its middle, by its edge distance), for stones that stand out of their
   mortar at a slant and pillowed rubble.
3. **Coursing that changes over a wall**: lower courses and longer stones near the ground, bands of another stone,
   larger stones at the corners, by a field over the place or a channel of the corners' context.
4. **Blocks laid to the courses**: corner stones, gate stones and merlons from the same `Ashlar` the look draws (the CPU side),
   so the real stones line up with the drawn ones.
5. **The rest of the castle's stone**: the batters, parapets and dressed trims, each its own pattern and numbers.
6. **The path tracer** draws no looks; it keeps the pictures.

## Building the castle while compiling

The build is a function of the plan alone: it reads no files and asks nothing of the user (the palette's pictures are
read later, by `structure::add`), and the same plan and seed give the same triangles. Som runs ordinary functions while
compiling (`@f()`, `docs/compile-time-code.md`), so `@castle().build(palette)` could put the finished castle in the
program as constant data: nothing built when the level starts, and none of the building in the program.

What could stop it, to find out first:

- **What the interpreter takes.** A plan holds function values (each detail's `when`, the damage field, the shade) and a
  list of trait objects (`List<any Detail>`). Whether the compile-time interpreter runs both is the first thing to try,
  on a small plan (`small_castle` in the level's tests).
- **How long it takes.** The build takes about a second compiled; interpreted it may take minutes, and on every
  compile of the level. Measure on the small plan, then the whole castle.
- **How big it is.** About 80 000 triangles, each corner a position, a normal, a picture's place, a colour and a context:
  some 10 to 15 MB of constants.
- **What can change while it runs.** `SOM_SEED`, the damage field, the walk doors: whatever is known only when the level
  starts can't be built while compiling. They would be constants, or the castle built twice (once while compiling, at
  seed 0, and again when one asks for another).

The middle road, if the interpreter is too slow: build the castle the first time the level runs and save it beside
the level (`structure::add` into a `.glb`, with the plan's hash in its name), and read that back while the plan and the
seed are the same.

## Details and plans not made yet

- **Cross-shaped loops**: an `Opening` with a horizontal arm (`arm`), cut as a plate the shape of the cross with a
  splayed chamber behind it.
- **Ground that isn't flat**: a height for the ground (`Scene::ground`), the batters reaching down to it, the walk
  stepping with it, the stairs and the courtyard following it.
- **Wards from rules**: a ward made from an outline and rules, not coordinates: towers at corners that turn enough
  and along stretches longer than a bowshot, the gatehouse on the side the approach is, stairs where a stretch of walk
  has none, the keep towards the back.
- **A ditch and a drawbridge**: a ditch along the outer ward's outline, and a bridge (or a drawbridge with its chains
  and counterweight) over it at each gate that is `exposed`; the garderobes then empty into it.
- **Spouts** that shed the walk's rain, each with a stain under it (`Scene::drips`); **ivy** up the damp faces that
  don't look out; a **well** where the courtyard's ground is free; **scaffolding** in a stretch's putlog holes.
- **The ways through, swept.** The sides of a way through a wall (`gate_sides` in `packages/castle/gates.som`) are still
  the castle's: they are the profile's own shape, and belong in the sweep. The stairs up to a walk are the castle's too,
  and could be a claiming detail on a wall's inside.
- **Tags as enums.** What a face is (`outside`, `merlon`, `timber`) is a string the program names and the palette and
  the predicates compare. A program could say its tags as an enum of its own, the structure package taking them
  through a trait (a tag's name and its material), so that a misspelt tag is an error and not a face of the wrong
  stone. The level's tests already say what each part is made of as one (`Made`).
- **Enums and the GPU.** A shader can use an enum, but the host can't give the GPU one in its uniforms or buffers: a
  struct the GPU is given keeps a number (`Sky::kind`, `scene::Light::kind`, a material's packed kinds), and the program
  says it by the enum (`SkyKind`, `model::Kind`), turned to its number (`as i32`) where it is handed over.

## How fast it is built

The level's castle (about 80 000 triangles) is built in about 40 ms, compiled; it took 112 ms before each structure
had a box (`Scene::boxes`) that a place is looked for in first. Profiled (`som run --profile` of a program that builds
it), most of what is left is the hoarding asking each face's neighbours about themselves (`facets_of` again for each
face it is built on) and the openings' places asking what is in front and behind (`Scene::occupied`, a few times a
place). What a spot is told that its predicate may not ask (`to_gap`, `exposed`, the damage) is about 1% of it: not
worth working out later.
