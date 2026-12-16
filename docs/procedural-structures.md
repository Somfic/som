# Procedural structures: what there is, and where it goes next (2026-12-15)

What builds the castle in `example/level` today, and the larger steps written down for later: masonry drawn as it
is shaded, building the castle while compiling, and the details and plans not made yet. The pieces are
`packages/structure` (structures, details, crests, gaps, weathering, the sweep), `packages/rndr/gbuffer` (looks),
`example/level/castle.som` (the castle's plan, walls and towers) and `example/level/castle_design.som` (the level's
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

## Masonry drawn as it is shaded

Today the coursed stone, the ashlar, the rubble and the plinth are pictures drawn once by `testlevel` (the Rust tool),
saved as PNGs and repeated over every face: every course is the same height and every stone the same length, wherever
it is. A *masonry look* would lay the courses out per pixel instead, so that a program can say what its walls are built
of, and how.

- **Where the stones are.** A face already has its coordinates as masonry wants them: how far along the outline
  (`u`, the sweep's) and how far up the profile (`v`). The look works out which course a pixel is in, which stone of
  the course (each course offset from the one under it), and how far it is from a joint; a hash of the course and the
  stone gives each stone its own shade, as `stone_shade` does for the pictures now.
- **What each stone is.** Inside a stone, the look samples an ordinary picture at the stone's own coordinates (from its
  corner, a stone across), so a brick, an ashlar block or a field stone keeps the detail of a drawn or photographed
  surface. "Bricks made from this material" is which picture fills them.
- **Where it changes.** Courses lower and stones longer near the ground, bands of another stone at a string course,
  larger stones at the corners, closer joints in the dressed parts: a field over the place (as `damage` is) or a value
  the corners tell (a channel of the context), read by the look.
- **The same plan on the CPU.** The coursing is a function of a few numbers, as the weathering is, so the CPU can ask
  the same function where a course is: quoins, gate stones and merlons laid to the courses the look draws, and
  blocks that stand out of the face (`Part::rough_block`) at the places of real stones.

Not every stone can be laid by the look. Where the stones *are* the shape (steps, corner stones, an arch's stones, merlons,
a gate's jambs), the builder knows where each one begins and ends, and the look can't find that out from a face's
coordinates. So there are two ways a stone is laid, drawn by the one look:

- **Laid by the look**: the long plain faces of walls and towers, as above.
- **Laid by the builder**: each face of a stone tells the look which stone it is (a number, hashed for its shade as
  the look's own stones are) and where it is on that stone (coordinates from the stone's corner). The look shades it
  by that number, fills it with the picture at those coordinates, and draws the joint near its edges. The faces of one
  stone tell the same number, so they are one stone.

The stairs (`example/level/stairs.som`) are where this shows today: each face's picture is laid by where it is in the
world (`structure::picture`), so the stone runs over the steps as if they weren't there. Laid by the builder, a step
is one block: its tread (every strip), its worn front edge and its riser one stone, the joint where the riser meets
the tread below. The open side, now a face from the ground to each tread, is the step's end (a riser high, a tread
long) over a base the look lays, its course the riser (`style.walk / steps`), so that the courses of the base meet the
steps. A wide flight could be two or three blocks across, their joints staggered from one step to the next.

The corner stones (`CornerStones`) are laid by the builder already, but each course at its own height (`course`), not
the wall's: a stone can stand half a course off the joints beside it. They would ask `Coursing` where the courses are.
The wall's own stones longer near a corner is the look's, given how far the nearest corner is along `u`.

What is missing:

1. **A material's own numbers.** A look is given the material's pictures and factors (`gbuffer::Draw`), and nothing of
   its own. One masonry look for "small red bricks" and "large grey ashlar" needs a few numbers per material: the
   course's height and how much it varies, a stone's length, the joint's width and depth, which picture fills the
   stones, how much each stone's shade differs. That is a small block in `model::Material`, `scene::Skin` and `Draw`,
   given by the palette (`structure::Material`).
2. **Far away.** A procedural joint has no mipmaps: it shimmers in the distance. The look fades the joints and the
   shade of each stone to the average by how big a pixel is (`gpu::changes` of the coordinates), as a filtered
   picture would.
3. **Depth.** The pictures' heights drive parallax occlusion (`SOM_materials_height`). A drawn course needs its height
   worked out in the parallax loop too: the same function, called a few times more a pixel.
4. **The path tracer** draws no looks; it would keep drawing the pictures.
5. **Room in a corner of a mesh.** A stone the builder lays tells a number and two coordinates, and a face laid by the
   look how far its nearest corner is; the four numbers a corner tells (`model::Mesh::contexts`) are all taken (under a
   hole, across from it, below the top, from the middle of a walk). A second four, or `uv1` on a structure's meshes if
   nothing else wants it there: to be settled first, as it is what the builders and the look agree on.
6. **Seams at the joints.** A stone's own coordinates jump at each joint, and a picture looked up by how they change
   from a pixel to the next would take its smallest mipmap there, a line along every joint. The look takes how far the
   face's coordinates change (`Changes`), as `stone_shade` does, and each stone starts at its own place in the picture
   (by its hash), so that stones side by side don't show the same piece of it.

The steps: room in a corner for what a stone tells; a block of numbers per material for its look;
`structure::Coursing` (the function, on both sides, and tests of where it puts the joints); a masonry look in the
level, its stone drawn with it, compared against the pictures, with the far-away fade from the start; the stairs laid
by their builder, and the corner stones to the courses; then parallax.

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
- **The ways through, swept.** The sides of a way through a wall (`gate_sides` in `example/level/gates.som`) are still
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
