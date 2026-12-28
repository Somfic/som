# Experimental

*Status (2026-12-28): ideas. Nothing here is built or decided, and all syntax is a sketch.*

Language features that would make a large program easier to take apart and extend. They come from
`tria`, the game engine, whose creatures should become modular: any number of them, each as
complex as its dragon. Each idea says what's hard today, what it could look like, and what has to
be settled first. One that's taken up gets a doc of its own or a place in `TODO.md`, and leaves here.

| | Idea | Size | Status |
|---|---|---|---|
| 1 | [Recorded tests](#1-recorded-tests) | small | idea |
| 2 | [Arrays by enum](#2-arrays-by-enum) | medium | in `TODO.md` |
| 3 | [An enum of all that implement a trait](#3-an-enum-of-all-that-implement-a-trait) | large | idea |
| 4 | [Checked transitions](#4-checked-transitions) | medium | idea, waits for a need |
| 5 | [Indexes that belong to a list](#5-indexes-that-belong-to-a-list) | large | idea |
| 6 | [Units in types](#6-units-in-types) | large | idea |
| 7 | [Live constants](#7-live-constants) | medium | idea |

The sizes are guesses, made without looking at what each takes in the compiler. The order is the one
they'd help `tria` in.

## 1. Recorded tests

**Today.** To clean up code that works out a pose or a mesh, a test has to say that nothing
changed. What it should be is thousands of numbers, which nobody writes out by hand.

```som
@test
fn a_dragon_walks_as_it_did() {
    let pose = dragon().pose(Way::Walk, 0.5, 0.0)
    assert_recorded(pose, 0.001)
}
```

The first run writes the value to a file beside the test, which is committed. Later runs compare
with that, numbers within `0.001`, and a failure names the first field that differs:
`turns[14].x is 0.31, recorded as 0.28`. `som test --record` writes them anew.

Most of it is a library: `@for f in T` already goes over a struct's fields.

**To settle**
- Whether a missing recording fails in CI. It should, or a forgotten file passes for ever.
- How large values are kept: a hash is small, but can't say what differs or allow a margin.
- How a recording is named, for a test with several and for one that's renamed.

## 2. Arrays by enum

**Today.** A number that differs by kind is an `if` or a `match` where it's used. In `tria` that's
`if .on_toes() { 2.1 } else { 3.6 }`, in many places. This is in `TODO.md` ("Arrays by enum") for
`ecology`'s genes; creatures need the same.

```som
struct Stance { paces: [f32; Way] }

let stance = Stance { paces: [Walk: 1.12, Gallop: 2.1, …] }
stance.paces[way]                    // no check: every variant has its place
for pace, way in &stance.paces { … }
```

A variant left out is an error, so one that's added shows every table it's missing from.

**To settle**
- The literal: `[Walk: 1.12]` is new syntax. A `match` from the variant to the value may do.
- Whether `_: 0.0` may stand for the rest. It's handy, and gives up that error.
- Only enums without values in their variants, and how those with numbers of their own (`W = 87`) are placed.

## 3. An enum of all that implement a trait

**Today.** Parts that are added one by one are either an `enum`, which every new part has to be
written into, or a `List<any Trait>`, which calls through a pointer, can't be copied and can't be matched on.

```som
trait Grows { fn grow(&self, on: &Shape, mesh: &mut Mesh) }

struct Horns { … }
impl Grows for Horns { … }

/// A variant for each type that implements it, wherever that is.
enum Feature = every Grows

let features: List<Feature> = [Horns { … }, Crest { … }]
for one in &features { one.grow(&shape, &mut mesh) }
```

It implements the trait itself, by a `match`. It's `@Copy` where all of them are, and it's as large
as its largest variant. A new part is a new file, and nothing else changes.

**To settle**
- **How far "every" goes.** For the whole program, a package's enum depends on who uses it, and
  the package can't be compiled on its own. For the package alone it's simple, but a program can't
  add to it. Perhaps the package has the trait, and the program says `every`.
- Whether a `match` on it needs a `_`, as another file can add a variant.
- What numbers the variants get, if they're saved: by name is safe, by order isn't.
- A generic type that implements the trait has no end of variants. Leave those out, or an error?

## 4. Checked transitions

**Today.** What something is doing is an enum, and any variant can be set from any other. In `tria` a
flying animal's is `Air`: it comes down, lands, sits, gets up, dives or spins. That one that sits can't
dive before it has got up is only so because no code does it.

```som
enum Air {
    Up => Comes | Stoops | Spins
    Comes => Up | Lands | Spins
    Lands => Down
    Down => Rises
    Rises | Stoops | Spins => Up
}
```

Setting a variant that can't follow the one it is is an error. Typestate (`Door<Open>`) says this of a
type, for a value whose state is known while compiling. This is for one that changes as the program runs.

Worth building only if wrong transitions turn out to be a real mistake. First `tria`'s `Winging` gets
variants with values, `Stoops { prey, left }`, which som has.

**To settle**
- What's proven and what's checked as it runs: in a `match` arm the variant is known, elsewhere it isn't.
- How it's written for variants with values, and beside those with numbers (`W = 87`).
- Making a value anew, or replacing the whole struct it's in, goes round it. Is that allowed?

## 5. Indexes that belong to a list

**Today.** `[i]` needs a proof, and an index kept in a field has none. So it's
`xs.get(i) else continue`, which is safe and also quiet: if the index is wrong, the thing just
isn't there. To avoid that, `tria`'s skeletons are arrays of a fixed length, `[Bone; 94]`, and an
animal with more limbs doesn't fit.

```som
struct Rig {
    bones: fixed List<Bone>          // as long as it's made, for good
    jaw: index of .bones
    toes: List<index of .bones>
}

rig.bones[rig.jaw]                   // no check
```

An index is checked once, where it's made: `rig.bones.index(i)` gives an optional one.

**To settle**
- **Of which list.** One rig's `jaw` isn't another's. Inside a struct the field says it; for a
  variable or a parameter the type has to name the list, `index of rig.bones`.
- How much `@contract` already gives: `@contract jaw < bones.len` above the struct may do for a
  single field, and what's new is then the `List` of them.
- Lists that shrink. `fixed` leaves them out; one that only grows would be fine too.
- Arrays beside each other, a pose's turns for a rig's bones, are as long as each other. An index
  of the one should do for the other.

## 6. Units in types

**Today.** `distinct` keeps metres and seconds apart, but dividing them takes casts and gives a plain
number. `tria` writes units in comments instead ("how fast it goes, m/s"), where nothing checks them.

```som
fn stops_in(speed: f32<m/s>, brakes: f32<m/s2>) -> f32<m> = speed * speed / (2.0 * brakes)
```

`*` and `/` work the unit out, `+` and `<` need the same one, and none of it is there as the program runs.

**To settle**
- Where units are declared, and whether radians are one.
- Powers and roots: `sqrt` halves a unit, and `pow(0.34)`, which `tria` uses a lot, has none that makes sense.
- Vectors, `Vec3<m>`, and what a shader and C see: a plain number.
- Whether a number written out fits any unit. If it doesn't, all code gets longer.

## 7. Live constants

**Today.** How an animal moves is tuned by eye, in constants, and each try is a build and a start.

```som
@tune const NODS: f32 = 0.012
```

In a debug build it's a variable, which a screen in the program can list and change and `som`
can write back into the source. In a release build it's a plain constant.

**To settle**
- What's worked out from one while compiling can't follow. An error there, or no `@tune` in it?
- What the prover may know of it: its type, or a range that's given with it, `@tune(0.0, 0.1)`.
- Who writes it back: the program knows the value, and `som` knows the source.

## Not these

- **Inheritance.** A dragon that's a kind of flier that's a kind of animal is what makes shared code
  ask what it has before it. Parts and data don't.
- **Functions that go on next frame** (`@steps`, with a `next` that waits for the following frame). The
  compiler would make a state machine of it, which an enum with values is already. It reads better only
  for a sequence, and what an animal does is mostly a graph: from most states it can go to several
  others, or be interrupted. It also hides the state, and other code asks for that: whether a dragon
  dives at you, how long until it strikes, which way it means to land. Worth another look for long
  sequences that nothing looks into, as cutscenes are.
  It's a coroutine, which async/await is too, with something that wakes it once what it waits for is
  ready. So if som gets either, it's one feature with the other on top, and judged by waiting in
  general: a chain such as fetch, decode, upload, above all in the browser, whose main thread can't
  block. `@task` with `task.poll()` does a single step of that. What a step works on has to be lent to
  it anew each time (`go(&mut me)`), or the world would stay borrowed from one frame to the next.
- **Something new for blending structs.** Adding or mixing two, field by field, is an attribute with
  `@for f in T`, which som has.
