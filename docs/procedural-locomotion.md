# Procedural locomotion: gait, foot placement, and the ragdoll over them (2026-12-12)

What walks a figure in tria today, what is wrong with it, what the research says, and the steps to make it better.
The pieces are `libs/tria/gait.som` (`Gait`), `libs/tria/feet.som` (`FootPlacement`), `libs/tria/physical.som`
(`Physical`: a ragdoll over the base pose) and `libs/tria/player.som` (`Player`, which says how fast it goes).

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

## Open questions

- A walk that stops or turns on the spot: the settle steps decide how it looks. Tune on screen.
- Strafing and backwards walking: the landing is predicted along the model's front; a sideways walk needs the body's
  velocity direction, which `Player` has and `Gait` doesn't yet get.
- Stairs and slopes: the landing height is the capsule's plane until step 3.
