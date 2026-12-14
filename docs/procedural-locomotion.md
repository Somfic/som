# Procedural locomotion: gait, foot placement, and the ragdoll over them (2026-12-12)

What walks a figure in tria today, what is wrong with it, what the research says, and the steps to make it better.
The pieces are `packages/tria/gait.som` (`Gait`), `packages/tria/feet.som` (`FootPlacement`), `packages/tria/physical.som`
(`Physical`: a ragdoll over the base pose) and `packages/tria/player.som` (`Player`, which says how fast it goes).

## What there is

- `Gait` works out a walk with no clip: a cycle that advances with the *distance* gone, a stance (foot on the ground)
  and a swing (foot forward in an arc) for each leg half a cycle apart, `ik::two_bone` for the legs, a bob and a lean of
  the hips, and the arms swung against the legs. It writes a pose.
- `FootPlacement` runs after it (and after any clip: the robot has one) and puts the feet on the ground under them: a ray
  from above each ankle (`World::ground_ray`, which goes through the figure's own ragdoll), a planted weight by how far
  the animation lifts the foot, the leg re-solved to the ground, the pelvis dropped by the lowest foot, the sole turned
  to the slope.
- `Physical` runs a ragdoll over the result: the muscles pull to the base pose, the hips are held, the planted ankles are
  pinned, and the head and hands are pulled to where the base has them (`Simulation::reach`).

They are two things on purpose: the gait says what the legs do, foot placement adapts any base animation to the terrain
(a clip's too). The research agrees with that split (the Vulkan procedural IK tutorial describes placement as a
correction gated by a plant weight, so that it works over any base animation).

## What is wrong (measured and read, 2026-12-12)

1. **The feet have no inertia.** `Gait::place` works out each foot's target from the cycle every frame, relative to the
   body, so any change of speed or turn moves the target at once. Only the height offset is eased (`ease` 20 a second:
   a 50 ms time constant).
2. **A foot on the ground is not locked.** Its place is a function of the phase relative to the body, so with turning or
   acceleration it slides and jitters on the ground.
3. **The ragdoll takes it all in.** The planted ankles are pinned at the raw base places every frame, so what the base
   does wrong goes straight into the body.
4. **The two only meet in the finished pose.** The gait can't say where a foot will land and when, so placement can only
   react, never plan.

Fixed already: the ground ray went through the figure's own bones by skipping a fixed number of them, and a foot's planted
flag flickered 46 times in 200 frames of walking (now 4: `World::ground_ray`, a C++ body filter).

## What the research says

- Smooth the foot targets and the pelvis offset, with a critically damped spring or a factor of about 8 to 12, and
  adjust the pelvis before the leg solve (Vulkan "Foot Placement on Uneven Terrain"; Orange Duck, "Code vs Data Driven
  Displacement").
- Gate the correction by a plant weight, so IK refines the base animation and doesn't override it.
- Lock a planted foot (a foot-ground locking step before the IK).
- Predict the next footstep: find the time to the next foot-down, sample the terrain at the predicted landing, aim the
  swing at it (SIGGRAPH 2021 "The Right Foot in the Wrong Place"; a deck on advanced walk animation).
- For a physical biped, put the swing foot where balance wants it: SIMBICON (Yin, Loken, van de Panne 2007) and GENBICON
  (Coros et al. 2010, inverted pendulum), capture point and linear inverted pendulum (Parietti and Geyer 2011).

Not found: Overgrowth's or David Rosen's procedural locomotion material; nothing here claims to be theirs.

## The steps

Each is verified by measurement (a forced walk, the planted flag's flips, the biggest frame-to-frame jump of a drawn ankle)
and by tests, and committed on its own.

1. **Foot locking with planned swings.** Each foot is in *stance* (locked at a world point) or *swing* (a path from where it
   lifted to a landing point worked out from the body's place and speed). A foot lifts when it has trailed `reach`
   behind where it rests under the hip and the other foot is down; at a standstill `reach` is small, so a foot that was
   left out settles under the body one at a time. The path is smooth by construction and a change of speed or turn only
   moves the next landing. The hips' bob and the arms' swing come from where the feet are.
2. ~~**Critically damped springs** on the gait's and foot placement's outputs.~~ Dropped (2026-12-12, on feedback): the ragdoll
   over the base, with soft forces, does the smoothing, and the base does not have to be smooth. The gains of the ragdoll are
   the knobs (`Physical`: `reach`, `hands`, `arms`, `strength`).
3. **Footstep prediction.** The gait publishes each foot's state, time to land and landing point; `FootPlacement` samples
   the ground at the landing point and lifts the swing for it before the foot arrives.
4. **The ragdoll pins the locked foot,** not the raw base foot (`Physical`), and the pin is let go in the swing.
5. **Physical balance stepping** (SIMBICON/GENBICON, capture point): only if the ragdoll should balance and step on its own.
   Heavy; after the rest.

Then: per-bone weights over the base pose (looser arms and head, tight legs and spine), hit reactions by raising the
weight and easing back, a reach controller above `Simulation::reach` (a hand to a button, a lean when it is out of reach).

## Status (2026-12-12)

Done: step 1 (a foot locked in the world while it is on the ground, planned steps, a bent-knee walk with the pelvis rising and
falling by `bob`, a step width and an outward bow so a foot never goes close past the other), and step 4 in part (the gait's
state says which feet are pinned, and which legs the muscles swing).

Found and fixed on the way, in the ragdoll over the base:

- A ranged joint built further from the neutral stance than its range goes (a slouching spine) had the pose it was built in
  *outside* its range, so it sat against the limit: the head was 9 cm to one side and 9 cm forward standing still. A joint's
  range now always includes the pose it was built in (`Articulation::joint`).
- The drawn root came from the ragdoll, which rides on the pelvis by the bind pose, so a crouch the base put in the pelvis was
  applied twice: a 15 cm squat in a walk. The drawn root is the base's (`blended`).
- The muscles treat a leg as standing unless a source says it is lifted, and a standing leg's joints are damped for the whole
  body above: a swinging leg moved at a fifth of the speed it should and snapped when pinned. The gait says which feet are in
  a step (`Layers::set_lifted`), and the feet are pulled to the base like the head and hands, harder (a leg is heavy).
- A goal brakes a bone against the goal's own speed, not against standing still (`Reach::velocity`).
- Ground rays go through the figure's own bones (`World::ground_ray`, a C++ body filter).

Measured on a forced walk (the head against the base: at most 3.5 cm sideways, 7 cm along, 1 cm down; before: 16, 22 and 15).

## Next: arm swing and lean from balance, not from a rule (2026-12-12, the user's idea)

The arms swing and the trunk leans for a reason that can be computed, and computing it gives the right amount at any speed and
with a load, where a fixed swing angle (`Gait::swing`) gives one:

- **About the vertical axis:** each step turns the pelvis one way, and the legs, swinging against each other, carry angular
  momentum about it that the body has to give back to the ground or cancel. The arms swinging against the legs, and the
  chest turning against the pelvis, cancel it: they are what makes the sum of the body's angular momentum about the vertical
  axis stay near zero. Worked out from the bones' masses (the ragdoll has them, `Doll::masses`) and the base pose's velocities, the
  arms' swing is the amount that cancels the legs': faster, more; a heavy thing in a hand, a smaller swing of that arm for the
  same cancelling, since its swing carries more.
- **Over the feet:** the centre of mass has to be over the support (the stance foot, or between the two) at each moment of a
  step. Worked out from the same masses, it says how far the pelvis sways sideways over the stance foot and how far the trunk
  leans to make it so; a load carried on one side moves it, and the lean goes the other way, without a rule for it.

Two ways to get it: worked out in the gait from the base pose (a feedback on the arms' and the trunk's angles), or left to the
ragdoll, by giving the pelvis some freedom (a soft goal in place of the kinematic hold) so the physics finds it. The first is
cheap and predictable and the second is free but needs the pelvis driven by forces and a base that moves the pelvis the way
a step does (it has no yaw today). Probably the first, with the ragdoll's own masses, then the second where it is wanted.

**Done (first way, in `Gait::place`):** the legs' angular momentum about the vertical through the hips is worked out each frame from
Dempster's weight shares (`LEG_SHARE`, `ARM_SHARE`, `REST_SHARE`; the figure's `kilos`) and each leg's middle's velocity; the arms
counter-swing to give the share `cancel` back (a leaky integral of it: forward on the right as the left leg is), a load carried in a
hand (`Gait::carry`) makes that arm swing less in proportion to how much heavier it is to swing; the pelvis turns with the steps
(`yaw`) and the chest turns back (`twist`), the head against the chest; and the centre of mass sideways (legs, arms with what they
carry, the rest in the middle) against where the feet that are down are gives the pelvis's sway toward the stance foot and the
trunk's lean against a load (`sway`). Tests: the swing grows with speed, a loaded arm swings less and the pelvis goes the other way,
the pelvis turns and the chest turns back, the pelvis is over the foot that is down, and nothing moves at rest.

Still to do: the ragdoll finding the same for itself (a soft pelvis); the head and hands of the ragdoll over it also following.

## Valve's locomotion (the talk "The Right Foot in the Wrong Place", Half-Life: Alyx; read 2026-12-12)

Three systems, with the footstep as the thing they all revolve around:

- **Footstep prediction.** From the animation's foot data, the time at which the foot next lands, and from the root motion how far the
  character goes by then: that distance along the navigation path (and the orientation then: facing the next waypoint, or a target
  it keeps looking at) gives where it will be, and the foot's offset from it gives the landing position.
- **Stride retargeting.** A step is given by the *previous and the next footstep position*. The foot's motion is stored as a
  "foot base" (the part of the foot that stays parallel to the ground, like the boards of an elliptical machine) in coordinates
  relative to the stride (projected on the vector from the previous step to the next, and offsets from that), so the same animation
  can be played with the steps anywhere: shorter strides (with the step height shortened too), slopes, uneven ground, tight paths,
  with no sliding and the timing and style of the animation kept. Feet are turned the same way (a lerp of the orientations at the two
  ends, and the animation's deviation from it).
- **Animation selection** (motion matching) picks the clip that needs the least retargeting, with filters (a minimum of steps
  left, a distance remaining) and path samples by distance, not by time.

What that says about our split. The cut that matters is not "gait" against "foot placement" but *where the feet go* (footsteps,
chosen from the world: previous, next, and when) against *how a foot gets there* (a trajectory between two footsteps) against
*the legs and the pelvis that follow* (two-bone IK, pelvis drop, sole tilt). Our `Gait` does the first two for a walk and
`FootPlacement` does the third and corrects the first afterward, so they now pass data both ways (`set_ground`, `expected`): a sign
that the cut is in the wrong place. A footstep planner that looks at the terrain *before* the foot is sent (a foot per stair tread:
snap the landing to a tread and take the step length from the tread's depth, the way their stride retargeting shortens a stride) is
what "one foot per step" on stairs asks for.

## The three layers (refactored 2026-12-12, after Valve's talk)

```
Footsteps     (packages/tria/footsteps.som)  where each foot stands and will stand, and when: footprints in the world, chosen from the ground
    v
Gait          (packages/tria/gait.som)       how the body moves for them: the swing arc, the pelvis, the balance, the arms; ik for the legs
    v
FootPlacement (packages/tria/feet.som)       the legs' layer: the ground under each foot, the pelvis dropped to reach it, the sole to the slope;
                                         also for a clip, which has no footsteps of its own (`Leg::expect` is 0)
```

Data goes one way, down. `Footsteps::update` takes the world (`physics::World::ground_ray`, which goes through the figure's own
bones), the figure's place and speed, and does: the lift of the foot that has trailed too far (the rearmost when the other is down),
the choice of the footprint it will make (aimed at where the body will have it rest, then `snap`ped: the middle of a tread between
two risers; the toe pulled clear of an edge ahead and the heel of one behind; open ground left as aimed), the step going on and
landing, and the step length: a flight of stairs ahead (`tread_depth`: two risers in 1.2 m, a tread apart) makes it a tread less
what the body goes in the step, a foot to each tread, and eased back on the flat. `Gait::place` turns the footsteps into a pose.
`FootPlacement` reads `Gait::expected` (the height of the ground the gait means each foot to be on). The earlier callbacks between
the gait and foot placement (`set_ground`, `landing`) are gone.

Measured on the test level's 15 cm stairs (a forced walk up them in the real game): every one of eight treads had a foot, in the
middle (46 to 59 percent across), none sunk. Before, with the stride unchanged, a foot landed on every second tread, and one
landed with its toe against the first riser.

Hurrying (the sprint held, `Footsteps::hurry`), going forward up stairs whose risers are at most `SKIP_RISE` (22 cm: two of them
are what a leg lifts the body by in a step), a step takes two treads: the stride is four treads, a foot lands on every second one
(both feet on the same parity, as a person's do). The pace on stairs is not a constant: a foot's cycle there is the flat gait's at the
speed asked (its stride's length over that speed, `Gait::pace`), so a walk and a sprint keep their step rates, no quicker than
`STAIR_CYCLE` (0.7 s, about three steps a second: what legs do up stairs). On 30 cm treads that is 0.85 m/s walking (a foot to a
tread) and 1.7 m/s sprinting (two treads); the flat's own cycle at a sprint is shorter than the floor, so it is the floor that
sets it. Eased in and out with `skip`, like `stairs`.
Higher risers, going backwards or aside, and walking keep a foot to each tread.

What the research says about each layer, and what is in and what is not:

- **Footsteps.** Valve's footstep prediction (the time to the next landing and where the body will be then) is `update`'s aim; their
  stride retargeting's "previous and next footstep" is `Foot::previous` and `next`; a patent for stairs by shifting the phase so that
  feet land on tread centres (US 9,251,617) is `snap`, done on position and not on phase. Wu and Popovic plan each foot's trajectory
  at the start of a step, which is what lift-off does here. Not in: a path to look along (the aim is along the way the figure faces,
  not a navigation path), turning while a step is in the air, footholds that avoid obstacles, a clip's own foot contacts as the timing.
- **Gait.** Johansen's thesis, the base of Valve's retargeting, keeps the foot motion in a stride-relative frame (the foot base); here
  the path is an eased interpolation between two footprints with a lift, the same idea with a procedural curve. Not in: a foot base
  that stays parallel to the ground through the whole step (the sole is turned at the planted foot by the legs' layer), a stored
  stride-relative foot motion for a clip.
- **Legs.** Kovar, Schreiner and Gleicher's footskate cleanup blends what IK changes into the frames around it so that nothing pops,
  filters the root, and stretches the leg for what is left; ours eases the pelvis (`SINK_EASE`) and the leg clamps at its length.
  Not in: stretching the leg for the residual.

The knees are the IK's, and go the way the foot points (`Footsteps::facing`: the way a foot was put down, kept while it stands and turned to the way it will land in its step; `Gait::pole`, `Physical`'s leg solve): the pole is out in front of the middle of the leg along that, and the foot is turned to it. Taking the knee's direction from the ragdoll's thigh, which twists freely, had the drawn knees 20 centimetres in and out of the line of the leg; now they are within a millimetre.

Next in this line: a clip's foot contacts driving the same `Footsteps` (`Foot::swinging` and the footprints from what a clip's feet
do), so that the robot gets the terrain-aware landing and the legs' layer without the gait.

## The ragdoll finding the balance itself (first version, 2026-12-12)

`Physical::physical` (0 to 1, 0.5 by default) is how much of the balance the ragdoll is left to find. At 0 nothing is different: the
gait works the arms' swing, the chest's and head's turning back, the sway and the lean out (`Gait::balance` 1), and the pelvis is
pinned where the gait has it. Above 0, `Gait::balance` is `1 - physical` (what the gait works out is scaled by it, the pelvis's
turn with the steps stays), and the pelvis of the ragdoll is held by a soft spring in place of a pin (`Simulation::soften_hips`): a force
hard up (the body hangs from it) and soft along the ground, braked against the goal's own speed, and a torque for how far it is turned,
applied as a couple of impulses; the legs' feet stay pinned (stance) or pulled (a step). What is drawn has the root where the
body's pelvis is (`hips_deviation`: how far it is from where it was held, and turned, about the point it is held at), so a sway or a
turn shows.

Measured on a forced walk on the flat (the figure's forearms and head against its pelvis over 130 frames of a steady walk):

| `physical` | arms (`arms`) | hand swing | head sideways of the pelvis |
|---|---|---|---|
| 0 (worked out) | 0.4 | 0.38 and 0.38 m | -0.06 to 0.06 m |
| 0.5 | 0.4 | 0.26 and 0.25 m | -0.04 to 0.08 m |
| 1 (the ragdoll's own) | 0.4 | 0.14 and 0.29 m | -0.16 to 0.11 m |
| 1 | 0.15 | 0.16 and 0.14 m | -0.02 to 0.10 m |

The ragdoll finds an arm swing by itself (the arms are pendulums on a trunk that is turned by the steps), smaller than the worked-out
one, and more uneven and with more sway when nothing is worked out. Half and half is even and has the head steady, which is why 0.5.

What it is not: a controller for the centre of mass. Nothing here moves the pelvis over the foot that is down from the *real* weights of
the bodies (the ragdoll has them, `Doll::masses`, and their middles, `read_motion`): the sway is the gait's share, and what the
body does for itself. And a load carried in a hand (`Gait::carry`) is only in the gait's arithmetic, not a weight on the hand's body.
Next here: the centre of mass from the bodies (loads as mass on the hand), steering the pelvis's goal by it.

## The centre of mass steering the balance (2026-12-12)

`Simulation::centre_of_mass` / `capture_point` (Hof's extrapolated centre of mass: the centre plus its velocity times `sqrt(h/g)`) / `support_of` (the middle of the feet that stand), loads carried in a hand as virtual weights (`Gait::carry`, `Simulation::set_load`). `Physical::centre` (0 off) steers the pelvis sideways and the waist's lean so that the capture point stays over the stance foot. Sideways only.

Measured in the lab (below), flat walk at the level's speed, rms sideways distance of the capture point from the stance feet, metres:

| physical | centre | no load | 15 kg in the right hand |
|---|---|---|---|
| 0 | 0 | 0.073 | 0.107 |
| 0 | 1 | 0.066 | 0.092 |
| 0.5 | 0 | 0.132 | 0.154 |
| 0.5 | 1 | 0.085 | 0.115 |
| 0.5 | 2 | 0.069 | 0.091 |
| 0.5 | 4 | 0.058 | 0.072 |
| 1 | 4 | 0.065 | 0.078 |

The controller helps at every setting, more with gain; the price is head sway (0.11 m at gain 1, 0.15 at 4). `centre` stays 0 by default until it has been looked at on screen.

## The walk lab (2026-12-12)

`example/walklab/main.som` walks the level's real Dante (his skeleton, ragdoll, gait, feet and balance) in a Jolt world with no window, a sixtieth of a second a frame, and measures it: `som run example/walklab --cc cc -- walk|sweep|leg|head|bare|knobs|trace` prints a table in about 15 s, `som test example/walklab --cc cc` runs the checks. What the loop does between update and late update (figures put where their entities are) is reproduced in `advance`.

`lab_walk_against_normal` measures a steady walk by what clinical gait references give (the "normal" ranges are a mix of the references below and numbers from memory, which the table says: they are marked). Against it, at 1.3 m/s keys, Dante's walk is:

- right: speed, cadence (117/min), stride and step length, knee peak in the swing (69°), pelvis turn, pelvis rise and sideways range;
- **step width 0.28 m, normal 0.07–0.13**: the footprints are about twice as far apart sideways as a person's (heel to heel);
- **stance 0.57 and both feet down 0.14 of the cycle at a slow walk**, normal 0.6 and 0.2: the feet are in the air too long when slow (fine at 1.8 m/s: 0.61 and 0.22);
- **knee bend standing 32°, normal 10–25**; **hip flexion 46° and extension 17°, normal ~30 and ~10**: the legs are bent and swung more than a person's at the same stride;
- **pelvis tilt 11°, normal 4–9**;
- **arm swing 20°, the low end**;
- at 1.8 m/s (the level's speed) the cadence is 149/min: a brisk walk, not a normal one. That speed is a fast walk, so the table's HIGH there is mostly the speed's.

References found: normal knee flexion about 60–65° in the swing, hip about 30° flexed at contact and 10° extended, ankle plantarflexing to about 20° at loading ([Missouri PM&R, Normal Gait](https://medicine.missouri.edu/sites/default/files/pm-r/Normal_Gait.pdf), [Wikipedia, Lower-limb walking pattern](https://www.wikipedia.com/wiki/Lower-limb_walking_pattern)); stride 1.68–1.72 m, step 0.68–0.85 m, double support 21–24 %, 113–118 steps/min fast ([PMC8217618](https://pmc.ncbi.nlm.nih.gov/articles/PMC8217618/table/T3)); step width 0.10–0.13 m ([PMC6660692](https://pmc.ncbi.nlm.nih.gov/articles/PMC6660692/table/Tab2)); the centre of mass goes about 5 cm up and down and 5–6 cm sideways ([Kinematic analyses of gait](https://ouhsc.edu/bserdac/dthompso/web/gait/knmatics/gait.htm)). Arm swing and pelvis angle ranges were not found and are from memory.

## Tuned against the lab (2026-12-12)

From the table above: footprints now go on a base 0.12–0.13 m wide (`width` is how far a foot is put in from under its hip, -0.06; the swing's bow outward is its own `BOW`), duty 0.62 (the slow walk was in the air too long), the swing foot rises less (`lift` 0.07 of the leg) and peaks early (`ARC_EARLY`) so it is lower on the way down, the arms cancel more of the legs' angular momentum (`cancel` 0.45) and the pelvis sways further (`sway` 1.0, the narrower base needs less shift to be over a foot). The lab's 'knee while standing' was measuring the push-off bend, which is normal at 30-45 degrees; loading-response flexion (about 15 degrees just after contact, then straight again) is not modelled.

Left over at the level's default (`physical` 0.5), 1.3 m/s: hip flexion peaks at 39 degrees in the swing (normal about 30), pelvis turn 5.8 (6 to 12, from memory). At 1.8 m/s, a fast walk, the cadence is 149 a minute and the pelvis turns 17 degrees and tilts 12, which the ragdoll's soft pelvis adds. With `physical` 0 (the gait alone) the pelvis sways 0.12 m and the hip extends 25 degrees: the ragdoll is what keeps those down, so they are not to be taken from the gait.

## The head (2026-12-12)

`som run example/walklab --cc cc -- head` (and `bare`, `knobs`, `trace`) follows the head over a steady walk, in the world and after the steady drift is taken out: its range up, sideways and along, its acceleration (root mean square, and the most) and its jitter (how far it is from the mean of the five frames about it).

What a head does in a person, as far as the papers found say: the upper body's acceleration is *attenuated* from pelvis to head, mostly along the way of walking, and the vertical is the steadiest ([Mazzà et al. 2008](https://www.ncbi.nlm.nih.gov/pmc/articles/PMC2596778/)); head pitch stays small in space and above about 1.2 m/s it is tightly coupled to, and compensates, the head's vertical movement ([Frontiers in Human Neuroscience 2019](https://frontiersin.org/article/10.3389/fnhum.2019.00179/full)), which is to say the head is kept still and its translation limited. No source found gave numbers for the head's range or acceleration, so the check is relative: the head should shake no more than the pelvis, and the centre of mass goes about 5 cm up and sideways.

Measured, Dante at 1.8 m/s (the level's), acceleration rms along / up / sideways, m/s²:

| what is drawn | head | pelvis | peak | jitter |
|---|---|---|---|---|
| the gait alone (`weight` 0) | 0.1 / 0.2 / 6 | | 21 | 1 mm |
| the ragdoll's pose drawn (the level) | 65 / 23 / 66 | 20 / 19 / 9 | 512 | 11 mm |

So the head shakes three to five times more than the pelvis (a person's shakes less), and the gait alone doesn't: what the ragdoll adds is the shaking. It happens at the frames a foot lands or lifts: the head moves 7 cm sideways in a frame as a foot lands. With the planted feet no longer held kinematically (an experiment, not kept) the sideways acceleration falls from 66 to 11 and the peak from 512 to 122, along the way of walking it stays at 24–31: the pins on landing are most of it and something else pushes the trunk along as well. Weight 0.5 (half the ragdoll's rotations) and strength 0.5 do not fix it; strength 0.2 is unstable; halving the physics step makes it worse (more time at the same load) and is not a way.

### Fixed (2026-12-12)

Two changes, each measured in the lab:

1. **A foot put down is eased onto its pin** (`Doll::pin_ease`, `PIN_EASE` 0.15 s): the planted feet are kinematic bodies, and one that was set at where the base has it, from where the swinging leg had it, whipped the leg and the spine above it by 3 to 4 degrees in a frame (the spine table, `-- spine 1`). Eased in, the spikes are 1 to 2 degrees and the head's most acceleration at 1.8 m/s goes from 512 to 130 m/s2.
2. **What is drawn of the ragdoll is low-passed** (`Physical::calm`, `CALM` 0.05 s, every joint but the legs' and the pelvis's place): the rest was chatter at the step the physics is stepped at, 3 to 10 mm at the head. At the level's setting the head's acceleration along / up / sideways went from 65 / 23 / 66 to about 10 / 4 / 7 m/s2, its most from 512 to 34, its jitter from 11 mm to 2.5; the pelvis's own is 6 / 10 / 6. It costs the upper body 50 ms of lag behind the gait's (the feet are not low-passed). `dante_head_does_not_shake_…` checks the most and the jitter.

What is left is the trunk's own swinging (the head goes 20 cm sideways at `physical` 0.5, a person's about 5): the ragdoll finds the balance by leaning over the stance leg, and that is the next thing to look at.

### Sideways lean, arms, and the start of a walk (2026-12-12)

- **The head went 20 cm sideways at `physical` 0.5, now 7 cm at 1.8 m/s.** The cause was the soft pelvis rolling (10 degrees of obliquity) with the trunk riding on it (`-- lean 0.5 x` shows the head from the pelvis swinging 12 cm while the pelvis itself moved 3). `Physical::steady` (1.0) turns the waist back against the roll the pelvis has, so the head stays over where it was. The gait's own lean got its own share of the sway (`LEAN_SHARE`), which did not matter much.
- **The arms did nothing at the default**: the arms' swing was multiplied by the balance the gait leaves to the ragdoll, so at `physical` 0.5 it was halved, and a ragdoll does not swing its arms by itself. Arms swing in full now, whatever `physical` is (20 degrees to 22 at 1.8 m/s, 39 with the gait alone): the arms' muscles and the hands' pull (`-- arms`) move it by a few degrees only, so the rest is what the ragdoll takes off it.
- **Superseded the same day: a start is the foot first.** Asked to go from standing (`Footsteps::want`, set by `Player`), a foot lifts at once (the frame the key goes down) and aims `OPENING` (0.8) of a half-stride ahead; the body waits (`WAIT_SPEED`) until a foot is in the air, then picks up speed. The body is now at most 0.16 m ahead of the feet before the first landing (0.45 before).
- **A figure that started to walk fell forward before its feet caught up**: the capsule went from 0 to 1.7 m/s in a quarter of a second and the first foot lifted after 0.28 s with the body 0.45 m ahead of the feet. Now a start picks up speed at 2.5 m/s2 (`START_ACCEL`, which also makes the first steps slower) and the first foot lifts when the body has gone a little (the trailing a foot is let is `SETTLE + (half - SETTLE) * moving^2` and not linear in `moving`): the first foot lifts at 0.3 s and the body is 0.25 m ahead at most, as in a steady walk (`-- start`, and a check in the lab).

- **Leaning into the walk (2026-12-12):** with the soft pelvis the pelvis pitched forward with speed (6 degrees at 1.8 m/s, 3 at 1.3, none standing) whatever the turn spring (3 times it changed nothing: it is not the spring), and the trunk rode it: 8.5 degrees of lean at the level's speed. The waist now turns back against the pelvis's pitch as well as its roll (`PITCH_BACK` 2: the muscles do not get as far as asked), leaving 2.8 degrees at 1.8 m/s and 1.8 at 1.3 (`-- posture`; checked in the lab). Why the pelvis pitches with speed is not known.

## Open questions

- A walk that stops or turns on the spot: the settle steps decide how it looks. Tune on screen.
- Strafing and backwards walking: the landing is predicted along the model's front; a sideways walk needs the body's
  velocity direction, which `Player` has and `Gait` doesn't yet get.
- Stairs and slopes: the landing height is the capsule's plane until step 3.

## Real-life references (2026-12-12)

The "normal" ranges the lab used until now were partly from memory, and some were wrong (the pelvis tilt of a real walk is 11 to 15 degrees, not 4 to 9; the knee's swing bend 69 to 81, not 55 to 70). `docs/walk-reference/` has a script that measures real motion capture (22 straight walks of the CMU database) with the lab's own definitions, the table of what people measure, and the caveats; `example/walklab`'s `walk` and `head` tables now print people's ranges. Dante at 1.3 m/s against them: step length, width, hip flexion, the shoulders' turn, the arms' swing, the head's sideways range (0.053 m) and acceleration are in range or near (along the way 7.4 against 3 to 6, jitter 1.7 mm against 0.7 to 1.3); the knee's swing bend is 54 degrees against 69 to 81, the pelvis turns 4 degrees against 8 to 15 and tilts 8 against 11 to 15, the pelvis rises 5.3 cm against 3.3 to 4.6 and goes sideways 3.4 cm against 4.4 to 9.6. At the level's 1.8 m/s, faster than any of the clips but the fastest few, the head still goes 10 cm sideways against 5 to 8.

## The gait is what is drawn, the ragdoll adds to it (2026-12-12)

After the lab showed that every problem came from drawing the ragdoll's pose at full weight (and patching what it did: pins eased in, a low-pass, counter-rotations at the waist), the roles were turned round:

- **`Physical::physical` is 0 by default**: the gait does the balance (sway, lean, the pelvis pinned where it has it), the ragdoll's pelvis is hard-pinned. The soft pelvis, `steady` and `centre` are still there for experiments, and for a figure that carries something heavy or is pushed.
- **The drawn pose is the gait's, with the ragdoll's turn added per part** (`Physical::trunk` 0.15 for the spine, neck and head; `Physical::loose` 1.0 for the arms and what hangs from the body, a coat; none for the legs and the pelvis, which are the gait's and foot placement's): `blended_by`, with the part of each joint worked out from the skeleton (`kinds_of`).
- **Found on the way: the gait moved and turned the wrong joint.** In Dante's skeleton the thighs hang from `pelvis` and the spine from `root hips`, its parent; the gait's sink, sway, yaw, lean and roll went to `pelvis`, so they never reached the trunk, and the chest's turning back against the pelvis was turning back against nothing. It is the meeting of the legs and the spine now (`Gait::pelvis`), and the gait's numbers were set again against people: yaw 0.15 and twist 0.9 (pelvis turns 9 degrees, the shoulders 10), the pelvis drops 0.12 rad on the side of the leg in a step with the trunk holding against 0.55 of it (the shoulders tilt 4 to 5 degrees), forward lean 0.02, a sway of 0.7 and slower easing (`BALANCE_EASE` 8, `SINK_EASE` 12), the hips lower by 3 cm on both feet (`BOUNCE`), a swing foot that goes 0.14 of the leg up with its peak early.

Dante at 1.3 m/s against the CMU walks (`-- walk`, `-- head`): in range are step length and width, the knee's swing bend (70), pelvis turn, tilt and sway, the shoulders' turn and tilt, the arms' swing, the head's rise (3.5 cm) and its acceleration up (6.3) and sideways (3.6), jitter 1.4 mm, trunk lean 1.7 degrees. Over: hip flexion 42 (31 to 40), knee at push-off 46. Under: the pelvis's rise 3.1 cm (3.3 to 4.6), the head's sideways range 3.1 cm (4.5 to 10), its movement along the way of walking (acceleration 0.8 against 3 to 6: the trunk does not surge).

## The ragdoll as a correction, not the figure (2026-12-12)

The measurements (head 65 m/s2 with the ragdoll drawn against 0.1 with the gait alone, the pelvis pitching with speed, the soft pelvis's roll carried up the trunk) said the structure was backwards: the figure drawn was the ragdoll's, and each patch undid what it did. Now the gait is the figure and the ragdoll adds to it, per joint (`Physical::trunk` 0.15 for the spine, neck and head; `loose` 1.0 for the arms and what hangs from the body, the coat; none for the legs and the pelvis, which are the gait's and foot placement's), and the balance is the gait's (`Physical::physical` 0 by default: the pelvis is pinned where the gait has it, so there is no deviation to counter).

Found on the way: in Dante's skeleton the legs hang from `pelvis`, which hangs from `root hips`, and so does the spine: so everything the gait did to the pelvis (sink, sway, turn, lean, and now a roll) moved the legs and **not the trunk**; that is why the head never bobbed with the hips and the trunk counter-turns were doing something other than what they meant. The gait now moves and turns the joint where the legs and the spine meet. With that, retuned against the reference clips: the pelvis turns 2.5 times as far (`yaw` 0.15), the shoulders turn against it (`twist` 0.9), the pelvis drops on the side of the leg in a step (`roll`) and the trunk keeps most of it off the shoulders (`hold` 0.55), the hips are lower on both feet (`BOUNCE`, `dip`), sway eases at 8 a second and the hips' height at 12.

Dante at 1.3 m/s, gait with the ragdoll's small share, against 13 people: in range on knee swing, pelvis turn, tilt and sideways, the shoulders' turn and tilt, the arms' swing, the head's range up (0.03 against 0.033 to 0.046) and sideways (0.03 against 0.045 to 0.10), its acceleration up (5.8) and sideways (3.6) and its jitter (1.3 mm); a little out on hip flexion (42 against 31 to 40) and the pelvis's rise (0.031 against 0.033); and too still along the way (the head's acceleration 0.7 against 3 to 6, its range 0.8 cm against 3 to 4.5).

Then the hips' fore-and-aft (`Gait::lead`: ahead of a steady walk on both feet, behind over the one that stands, 3 cm over a step: the head's range along the way went from 0.8 to 3.1 cm against 3 to 4.5, its acceleration from 0.7 to 1.8 against 3 to 6) and the swing foot's arc (`ARC_NARROW` 2.4: the foot comes down sooner and is near the ground longer, which holds the thigh back late in the step: knee 73 and hip flexion 37.6 degrees against 69 to 81 and 31 to 40, where a higher lift alone raised both). At 1.3 m/s everything the lab compares is now in range of the 13 clips except the knee's push-off bend (46.8, the literature's 30 to 45) and, with `physical` 0.5 (the old way), the pelvis ones.

**Arms (2026-12-12).** People do not walk with their arms straight down: the 10 clips measured have the elbow bent 25 to 30 degrees on average, 14 to 38 over a stride and more bent as the arm swings forward, the upper arm hanging a few degrees behind the vertical and a few out (1 to 9), the hands 3 to 7 cm ahead of the shoulders. Gait now bends the elbows (`ELBOW_STILL` 9 degrees standing, `ELBOW_WALK` 24 walking, and `ELBOW_FOLLOW` 1 radian for each radian the shoulder swings forward), hangs the upper arm 4 degrees behind and 6 out, and swings it less (`cancel` 0.3); at 1.3 m/s the elbow is 25 degrees on average (14 to 38), the arm 4 out, the hands 7.8 cm ahead and the swing 34 degrees, all in range of the clips.

## Stopping and turning (2026-12-12)

**Stopping.** The body stopped in a tenth of a second (an exponential ease at 10 a second) while the feet took 1.2 s and three steps to come together, the front foot 0.69 m ahead of the hips. A figure now slows at 3 m/s2 (`STOP_DECEL`, as it speeds up at 2.5): still after 0.7 s and two steps, the feet level (5 cm apart along the way), `-- stop`.

**Turning.** From the CMU clips with curved paths (subject 16: 16_17 to 16_20, 16_27 to 16_30, 16_42, 38_03, 39_11; `cmu_turn.pl`): at 1.4 to 1.9 m/s and 0.85 to 1.25 rad/s the trunk leans into the turn by 2 to 7 degrees, about half of what its acceleration would lean a stick (`atan(v w / g)` is 8 to 14); the pelvis is turned toward the turn from the way the body goes by 2 to 11 degrees, the shoulders 4 to 16 and the head 4 to 20 (inconsistent: some do not look ahead at all). Gait now measures how fast the way he goes is turning (`turning`, eased) and leans into it (`LEAN_TURN` 0.45 of the stick's angle), and turns pelvis, shoulders and head toward it by 0.12, 0.17 and 0.26 radians for each radian a second (`PELVIS_LEAD`, `SHOULDER_LEAD`, `HEAD_LEAD`): at 1.5 rad/s he leans 3 to 8 degrees and his shoulders are 11 to 18 degrees toward it (`-- turn`). A sharp 90 degree turn on the spot (16_09, 16_10: the head 40 degrees ahead, the trunk 40 degrees over) is not covered: there is no turn-in-place step yet.

## Walking and falling (2026-12-12)

R in the level (`Player::limp`) lets the player fall as a ragdoll and stands him up again. While limp, `Physical` releases the ragdoll (no pins, no held hips, no reaches or lifted legs, the muscles off) and the simulation draws it; the capsule waits on the ground under the ragdoll's hips so the camera stays with it; stood up, the capsule is where he lies, the gait forgets where its feet were (`Gait::forget`) and the figure is drawn over its ragdoll again. `-- limp` and a lab check: the head is at the floor 0.1 s after 0.6 s of falling, and a second later he is up and walking. The ragdoll keeps the walk's speed when it is let go (it flies about 1.5 m on, faster than a person falls): not tuned.

**Drawing between physics steps (2026-12-12).** The physics steps at 60 a second and a frame takes none, one or two of them, so a ragdoll that was drawn where the last step left it moved by none, one or two steps' worth between frames: a shake at the speed it falls. `Simulation::advance` now remembers where the bodies were before the last step it takes (`snapshot`) and how far into the next one the clock is (`alpha`), and what is drawn (`poses_drawn`, and `hips_drawn` for the camera) is blended between the two; the one frame of delay that costs is at most a step. What the code reads to act on (`poses`, `pose_of`, `hips_position`) is the state as it is.

## Strafing and walking backwards (2026-12-12)

Hold the right mouse button (`Player::aim`, with the mouse captured) and the figure faces where the camera looks and goes any way from there: W, A, S, D and their pairs. Steps are made along the way he goes (`Footsteps::way`, set by `Player`), his feet still point the way he faces, and a step is shorter the further the way is from forward (`BACK_STRIDE` 0.9, `SIDE_STRIDE` 0.75 of a forward step at the same speed) and slower (`BACK_SPEED` 0.45, `SIDE_SPEED` 0.5 of forward); the forward lean of the pelvis goes with how much of the way is forward. `-- strafe` prints each direction; the lab checks the walk backwards.

Reference: the CMU clips of subject 136 (`136_29`, `136_30`, `136_25`, "normal walk backwards": 0.5 to 0.7 m/s, 92 to 99 steps a minute, 0.47 to 0.50 m a step, the trunk upright, knee 66, hip 28 to 32 degrees; the other backward clips of that subject are crouched: trunk 37 to 49 degrees over). Backwards Dante goes 0.81 m/s, 120 steps a minute, 0.42 m a step, knee 66. Sideways there is no reference (the CMU sidesteps, subject 83, are single steps): 0.9 m/s, 130 steps a minute, 0.41 m a step, the feet crossing by up to 25 cm and 57 cm apart at the most; a step-and-close that keeps the feet from crossing is not built.

## Switching the player's model (2026-12-12)

The player has a `Casting` (the "model" list in Properties) like the other figures: picking another makes the player that model where he stands, and `recast` now also makes his gait and foot placement again for the new skeleton (refused, and he stays as he was, if it has no legs they can find), his ragdoll without reflexes or balance as before, overlaid, and `Physical` forgets what it learned of the old skeleton (`Physical::reset`); the camera's pivot goes with his height. In the lab (`-- models`) each model in the folders can be picked while he walks and he walks on in it, 24 to 643 joints.

**Models with other units and stances (2026-12-12).** Picking `ManBaseRigged` put the figure on the floor with its legs up: that skeleton is in centimetres (a scale of 0.01 in its `origin`), and `Pose::places` has the origin in it already, while the gait, foot placement and `Physical` mapped model to world by `place * origin` again (invisible for Dante, whose origin is the identity) and `ik::move_joint` set the root in the wrong unit (the hips went 98 cm to 0.98 cm). Now the model's places go to the world by the figure's place alone, and the root is set in the origin's units. All nine models in the folders stand and walk (`-- models`). A model that stands with its legs wide (the Aqua Sarah) walked with them wide: the footprints were put at the model's own ankles plus a fixed width. They are now put where a person's go whatever the model's stance (`Gait::width` is worked out from the rest offset: `WALK_WIDTH` 0.11 m apart, for a 0.9 m leg): 0.095 to 0.124 m for each of the models. The figure when standing still is still the model's own stance. The picking of a model with no legs the gait can find (the BrainStem) is refused and he stays as he was.

**Standing and jumping keep the person's stance too (2026-12-12).** Standing still the feet went back to the model's own width, and in the air the feet were tucked from the model's own rest positions. Now the footprints' resting places are `StepRules::stand` in from under the hips (`STAND_WIDTH` 0.16 m apart for a 0.9 m leg; `-- stance` prints each model: 0.14 to 0.18 m) and walking goes from there to `width` (0.11 m), and the tucked feet of a jump are put at the same stance (`Gait::stand`).

## Running and crouching (2026-12-12)

**Controls.** Left shift held runs (`Player::run_speed` 4.5 m/s), C toggles a crouch (`Player::crouched`, 0.45 of a walk's speed); what he is asked to go at is reached at 2 m/s2 up and 3 down (`cruise`). The gait works out how much of a run it is from how fast he goes (`Gait::run`: none under 2 m/s, all at 3, eased) and how crouched he is from `Gait::crouching`.

**Run, from the CMU clips** (35_17 to 35_26, 3.1 to 3.6 m/s; 16_35 to 16_56, jogs and runs 2.3 to 4.1; their foot contacts are too crude for cadence and stride, the rest is measured): the knee's peak bend 98 to 118 degrees, hip flexion 38 to 49, elbows 104 to 115 and held there, the arms' swing 30 to 47, the trunk 3 to 7 degrees over, the pelvis rising 0.09 to 0.126 m a step, the head's acceleration up 11 to 14 m/s2 (a walk's is 3 to 7) with a jitter near 3 mm; strides of 2.2 to 2.55 m at 3.4 to 3.6 m/s and 2.6 m at 3.9. The gait: a foot may leave the ground while the other is nearly down (`FLIGHT_FROM`) so there is a time with neither (a third of it, `RUN_DUTY` 0.34 of a step on the ground), strides 1.75 times as long and growing with speed (`RUN_STRIDE`), feet landing nearer the middle, a swing foot 2.6 times as high (`RUN_LIFT`), the hips following flight and stance as a critically damped spring (`RUN_OMEGA`: a step in height there gave 35 m/s2 of acceleration, the spring 15), elbows bent 115 degrees (`ELBOW_RUN`), the pelvis 6 degrees more over (`RUN_LEAN`), the counter-swing twice as strong. At 3.5 m/s: stride 2.5, neither foot down 0.35 of the time, knee 105, hip 53, elbows 104, arms 39, the hips rise 0.078, trunk 7.5, head up 0.095 m and 15.7 m/s2. Above 3.5, to 4.5 m/s, the stride grows as speed^0.75: 3.0 m at 180 steps a minute; there is no data past 4.1, so a sprint is extrapolated.

**Crouch, from the CMU crouched walks** (136_09 to 136_12: hips 0.77 against 0.92 m, trunk 38 degrees over, knee 110, hip 67, elbows 45, 0.63 to 0.77 m/s): hips down `CROUCH_DEPTH` (0.22 m for a 0.9 m leg), the trunk over `CROUCH_LEAN` (0.65 radian at the waist), elbows 23 degrees more bent, strides 30 percent shorter. Crouched, Dante: 0.81 m/s, knee 108, hip 58, trunk 38, elbows 41. The capsule is still 2 m high: a crouch does not yet take him under anything lower.
