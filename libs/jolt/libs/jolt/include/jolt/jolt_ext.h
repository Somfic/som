/* What joltc can't do from a language with no C++ callbacks. `use extern "jolt"` imports `jolt.h`,
 * which brings this in beside joltc's own header. Everything here takes joltc's handles. */
#ifndef JOLT_EXT_H_
#define JOLT_EXT_H_ 1

#include "joltc.h"

#ifdef __cplusplus
extern "C" {
#endif

/* What a ray met first. `fraction` is how far along it; `normal` faces
 * back at the ray, length 1; `body` is the `JPH_BodyID`. */
typedef struct JoltExtHit {
	float fraction;
	JPH_Vec3 point;
	JPH_Vec3 normal;
	JPH_BodyID body;
} JoltExtHit;

/* The closest thing the ray from `origin` along `direction` (its length is how far it goes) meets, with the
 * surface's normal there. joltc's `JPH_NarrowPhaseQuery_CastRay` gives the body and the fraction, and
 * the normal takes a lock on the body. */
bool JoltExt_CastRayClosest(const JPH_PhysicsSystem* system, const JPH_RVec3* origin, const JPH_Vec3* direction, JoltExtHit* hit);

/* The same, but not the bodies of ragdolls: what a foot or a camera stands on or is stopped by, which a figure's own bones are not. */
bool JoltExt_CastRayClosestNoRagdolls(const JPH_PhysicsSystem* system, const JPH_RVec3* origin, const JPH_Vec3* direction, JoltExtHit* hit);

/* Where a body touches another: a point on the other's surface, the other's normal there (length 1, toward the
 * body), how far the body is into it (less than 0 for a gap), and the other's `JPH_BodyID`. */
typedef struct JoltExtContact {
	JPH_Vec3 point;
	JPH_Vec3 normal;
	float depth;
	JPH_BodyID body;
} JoltExtContact;

/* What `body` touches, or comes within `margin` of, other than the bodies of its own collision group (the rest of
 * its ragdoll), as the solver would see it: for each body it touches, the corners of where their faces meet, four at
 * most. Up to `max` are written to `contacts`; how many there were. joltc's `JPH_NarrowPhaseQuery_CollideShape` gives
 * each hit to a C callback and no faces to make the corners from. */
int JoltExt_BodyContacts(const JPH_PhysicsSystem* system, JPH_BodyID body, float margin, JoltExtContact* contacts, int max);

/* A ragdoll part that hangs from its parent on a hinge: a knee or an elbow. joltc's
 * `JPH_RagdollSettings_SetPartToParent` takes only a swing and twist. The positions and axes are in the space
 * the ragdoll is made in, the world's, the way the settings say. */
typedef struct JoltExtHinge {
	JPH_RVec3 point1;
	JPH_Vec3 hingeAxis1;
	JPH_Vec3 normalAxis1;
	JPH_RVec3 point2;
	JPH_Vec3 hingeAxis2;
	JPH_Vec3 normalAxis2;
	float limitsMin;
	float limitsMax;
	float maxFrictionTorque;
} JoltExtHinge;

void JoltExt_RagdollSettings_SetPartToParentHinge(JPH_RagdollSettings* settings, int partIndex, const JoltExtHinge* hinge);

/* Keeps a ragdoll's parts from colliding with their parents, and with any other part they touch or come
 * within `distance` of when its `count` parts are where `positions` (x, y, z each) and `rotations` (x, y, z, w
 * each) put them: a rig's bodies that overlap where they're made (a thigh and the twist bones beside its knee)
 * would push each other apart from the first step. joltc's `DisableParentChildCollisions` takes the pose as
 * matrices, an array of arrays som can't make. Call it once every part has its shape. */
void JoltExt_RagdollSettings_DisableOverlapping(JPH_RagdollSettings* settings, const float* positions, const float* rotations, int count, float distance);

/* How hard each bone's joint pulls towards the pose `JPH_Ragdoll_DriveToPoseUsingMotors` last gave it:
 * `strength[b]` for bone `b`, from 0, which turns its motor off (the joint goes limp), to 1, a spring of
 * `maxFrequency` hertz with `damping` (1 is critical). Call it after driving. joltc has no way to set a
 * swing and twist joint's motor. */
void JoltExt_Ragdoll_SetStrength(JPH_Ragdoll* ragdoll, const float* strength, int count, float maxFrequency, float damping);

/* How hard each bone's joint pulls, as a muscle does, instead of by `JoltExt_Ragdoll_SetStrength`'s frequency: for
 * bone `b`, a spring of `stiffness[b]` newton metres a radian and `damping[b]` newton metres a second a radian
 * that can't turn it with more than `limit[b]` newton metres. A stiffness of 0 turns its motor off. Call it
 * after `JoltExt_Ragdoll_SetStrength`, which it replaces the spring of. */
// Has every joint of `ragdoll` solved with `velocity` and `position` steps a step at least: the island it is in is, the rest of the world with the system's own.
void JoltExt_Ragdoll_SetSolverSteps(JPH_Ragdoll* ragdoll, unsigned int velocity, unsigned int position);
void JoltExt_Ragdoll_SetMuscles(JPH_Ragdoll* ragdoll, const float* stiffness, const float* damping, const float* limit, int count);

/* What Jolt needs set up once for the process before the first physics system, and taken down with the last:
 * joltc's `JPH_RegisterDefaultAllocator`, `JPH_CreateFactory` and `JPH_RegisterTypes`, counted, so that worlds
 * made and dropped one after another (a test's) don't make the factory twice. */
void JoltExt_Init(void);
void JoltExt_Exit(void);

/* The memory a step takes its working space from, `bytes` of it, got once. joltc can't make one, and
 * `JPH_PhysicsSystem_Update` wants it. */
JPH_TempAllocator* JoltExt_TempAllocator_Create(uint32_t bytes);
void JoltExt_TempAllocator_Destroy(JPH_TempAllocator* allocator);

#ifdef __cplusplus
}
#endif

#endif
