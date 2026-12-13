// What joltc can't do from a language with no C++ callbacks: see jolt_ext.h.

#include "jolt/jolt_ext.h"

#include <mutex>

#include <Jolt/Jolt.h>
#include <Jolt/Physics/PhysicsSystem.h>
#include <Jolt/Physics/Body/BodyLock.h>
#include <Jolt/Physics/Collision/RayCast.h>
#include <Jolt/Physics/Collision/CastResult.h>
#include <Jolt/Physics/Collision/CollisionCollectorImpl.h>
#include <Jolt/Physics/Collision/CollideShape.h>
#include <Jolt/Physics/Collision/ManifoldBetweenTwoFaces.h>
#include <Jolt/Physics/Body/BodyFilter.h>
#include <Jolt/Physics/Constraints/HingeConstraint.h>
#include <Jolt/Physics/Constraints/SwingTwistConstraint.h>
#include <Jolt/Physics/Ragdoll/Ragdoll.h>
#include <Jolt/Core/TempAllocator.h>

using namespace JPH;

static void Put(JPH_Vec3* to, Vec3 v)
{
	to->x = v.GetX();
	to->y = v.GetY();
	to->z = v.GetZ();
}

static Vec3 Get(const JPH_Vec3* v)
{
	return Vec3(v->x, v->y, v->z);
}

// The closest thing a ray meets among the bodies `filter` lets through.
static bool CastClosest(const JPH_PhysicsSystem* system, const JPH_RVec3* origin, const JPH_Vec3* direction, JoltExtHit* hit, const BodyFilter& filter)
{
	auto physics = reinterpret_cast<const PhysicsSystem*>(system);
	RRayCast ray(RVec3(origin->x, origin->y, origin->z), Get(direction));
	RayCastResult result;
	if (!physics->GetNarrowPhaseQuery().CastRay(ray, result, {}, {}, filter))
		return false;

	RVec3 point = ray.GetPointOnRay(result.mFraction);
	hit->fraction = result.mFraction;
	hit->point = { (float)point.GetX(), (float)point.GetY(), (float)point.GetZ() };
	hit->body = result.mBodyID.GetIndexAndSequenceNumber();

	BodyLockRead lock(physics->GetBodyLockInterface(), result.mBodyID);
	Vec3 normal = Vec3::sAxisY();
	if (lock.SucceededAndIsInBroadPhase())
		normal = lock.GetBody().GetWorldSpaceSurfaceNormal(result.mSubShapeID2, point);
	Put(&hit->normal, normal);
	return true;
}

bool JoltExt_CastRayClosest(const JPH_PhysicsSystem* system, const JPH_RVec3* origin, const JPH_Vec3* direction, JoltExtHit* hit)
{
	return CastClosest(system, origin, direction, hit, BodyFilter());
}

// Everything but the bodies of ragdolls, which are the only bodies in a collision group (each ragdoll is made with one of its own).
class NoRagdolls final : public BodyFilter
{
public:
	bool ShouldCollideLocked(const Body& inBody) const override
	{
		return inBody.GetCollisionGroup().GetGroupID() == CollisionGroup::cInvalidGroup;
	}
};

bool JoltExt_CastRayClosestNoRagdolls(const JPH_PhysicsSystem* system, const JPH_RVec3* origin, const JPH_Vec3* direction, JoltExtHit* hit)
{
	return CastClosest(system, origin, direction, hit, NoRagdolls());
}

// Every body but `self` and the others of its collision group.
class OtherThanGroup : public BodyFilter
{
public:
	OtherThanGroup(BodyID self, const CollisionGroup& group) : mSelf(self), mGroup(group) {}

	bool ShouldCollide(const BodyID& body) const override
	{
		return body != mSelf;
	}

	bool ShouldCollideLocked(const Body& body) const override
	{
		const CollisionGroup& other = body.GetCollisionGroup();
		if (mGroup.GetGroupID() == CollisionGroup::cInvalidGroup)
			return true;
		return other.GetGroupID() != mGroup.GetGroupID() || other.GetGroupFilter() != mGroup.GetGroupFilter();
	}

private:
	BodyID mSelf;
	CollisionGroup mGroup;
};

int JoltExt_BodyContacts(const JPH_PhysicsSystem* system, JPH_BodyID body, float margin, JoltExtContact* contacts, int max)
{
	auto physics = reinterpret_cast<const PhysicsSystem*>(system);
	BodyID id(body);
	RefConst<Shape> shape;
	RMat44 transform;
	CollisionGroup group;
	{
		// Let go of it before the query, which locks the bodies it meets.
		BodyLockRead lock(physics->GetBodyLockInterface(), id);
		if (!lock.Succeeded())
			return 0;
		const Body& found = lock.GetBody();
		shape = found.GetShape();
		transform = found.GetCenterOfMassTransform();
		group = found.GetCollisionGroup();
	}

	CollideShapeSettings settings;
	settings.mMaxSeparationDistance = margin;
	settings.mCollectFacesMode = ECollectFacesMode::CollectFaces;
	RVec3 base = transform.GetTranslation();
	AllHitCollisionCollector<CollideShapeCollector> collector;
	OtherThanGroup filter(id, group);
	physics->GetNarrowPhaseQuery().CollideShape(shape, Vec3::sOne(), transform, settings, base, collector, { }, { }, filter);

	int count = 0;
	for (const CollideShapeResult& hit : collector.mHits)
	{
		Vec3 axis = hit.mPenetrationAxis.NormalizedOr(Vec3::sAxisY());
		ContactPoints on1, on2;
		ManifoldBetweenTwoFaces(hit.mContactPointOn1, hit.mContactPointOn2, axis, margin, hit.mShape1Face, hit.mShape2Face, on1, on2, base);
		if (on2.empty())
		{
			on1.push_back(hit.mContactPointOn1);
			on2.push_back(hit.mContactPointOn2);
		}
		if (on2.size() > 4)
			PruneContactPoints(axis, on1, on2, base);
		for (Vec3 point : on2)
		{
			if (count >= max)
				return count;
			RVec3 world = base + point;
			JoltExtContact& contact = contacts[count++];
			contact.point = { (float)world.GetX(), (float)world.GetY(), (float)world.GetZ() };
			// The axis moves the other out of this body, so its surface faces back along it.
			Put(&contact.normal, -axis);
			contact.depth = hit.mPenetrationDepth;
			contact.body = hit.mBodyID2.GetIndexAndSequenceNumber();
		}
	}
	return count;
}

void JoltExt_RagdollSettings_SetPartToParentHinge(JPH_RagdollSettings* settings, int partIndex, const JoltExtHinge* hinge)
{
	auto ragdoll = reinterpret_cast<RagdollSettings*>(settings);
	HingeConstraintSettings* joint = new HingeConstraintSettings();
	joint->mSpace = EConstraintSpace::WorldSpace;
	joint->mPoint1 = RVec3(hinge->point1.x, hinge->point1.y, hinge->point1.z);
	joint->mHingeAxis1 = Get(&hinge->hingeAxis1);
	joint->mNormalAxis1 = Get(&hinge->normalAxis1);
	joint->mPoint2 = RVec3(hinge->point2.x, hinge->point2.y, hinge->point2.z);
	joint->mHingeAxis2 = Get(&hinge->hingeAxis2);
	joint->mNormalAxis2 = Get(&hinge->normalAxis2);
	joint->mLimitsMin = hinge->limitsMin;
	joint->mLimitsMax = hinge->limitsMax;
	joint->mMaxFrictionTorque = hinge->maxFrictionTorque;
	ragdoll->mParts[partIndex].mToParent = joint;
}

void JoltExt_RagdollSettings_DisableOverlapping(JPH_RagdollSettings* settings, const float* positions, const float* rotations, int count, float distance)
{
	auto ragdoll = reinterpret_cast<RagdollSettings*>(settings);
	if (count != (int)ragdoll->mParts.size())
		return;
	Array<Mat44> pose;
	pose.reserve(count);
	for (int i = 0; i < count; ++i)
	{
		const float* p = positions + 3 * i;
		const float* q = rotations + 4 * i;
		pose.push_back(Mat44::sRotationTranslation(Quat(q[0], q[1], q[2], q[3]).Normalized(), Vec3(p[0], p[1], p[2])));
	}
	ragdoll->DisableParentChildCollisions(pose.data(), distance);
}

static void Spring(MotorSettings& motor, float frequency, float damping)
{
	motor.mSpringSettings.mMode = ESpringMode::FrequencyAndDamping;
	motor.mSpringSettings.mFrequency = frequency;
	motor.mSpringSettings.mDamping = damping;
}

void JoltExt_Ragdoll_SetStrength(JPH_Ragdoll* handle, const float* strength, int count, float maxFrequency, float damping)
{
	auto ragdoll = reinterpret_cast<Ragdoll*>(handle);
	const RagdollSettings* settings = ragdoll->GetRagdollSettings();
	for (int bone = 0; bone < count; ++bone)
	{
		int index = settings->GetConstraintIndexForBodyIndex(bone);
		if (index < 0)
			continue;

		TwoBodyConstraint* constraint = ragdoll->GetConstraint(index);
		float s = strength[bone];
		float frequency = maxFrequency * (s < 1.0f ? s : 1.0f);
		if (constraint->GetSubType() == EConstraintSubType::SwingTwist)
		{
			auto joint = static_cast<SwingTwistConstraint*>(constraint);
			Spring(joint->GetSwingMotorSettings(), frequency, damping);
			Spring(joint->GetTwistMotorSettings(), frequency, damping);
			if (s <= 0.0f)
			{
				joint->SetSwingMotorState(EMotorState::Off);
				joint->SetTwistMotorState(EMotorState::Off);
			}
		}
		else if (constraint->GetSubType() == EConstraintSubType::Hinge)
		{
			auto joint = static_cast<HingeConstraint*>(constraint);
			Spring(joint->GetMotorSettings(), frequency, damping);
			if (s <= 0.0f)
				joint->SetMotorState(EMotorState::Off);
		}
	}
}

static void Muscle(MotorSettings& motor, float stiffness, float damping, float limit)
{
	motor.mSpringSettings.mMode = ESpringMode::StiffnessAndDamping;
	motor.mSpringSettings.mStiffness = stiffness;
	motor.mSpringSettings.mDamping = damping;
	motor.SetTorqueLimit(limit);
}

void JoltExt_Ragdoll_SetSolverSteps(JPH_Ragdoll* handle, unsigned int velocity, unsigned int position)
{
	auto ragdoll = reinterpret_cast<Ragdoll*>(handle);
	for (size_t i = 0; i < ragdoll->GetConstraintCount(); ++i)
	{
		TwoBodyConstraint* constraint = ragdoll->GetConstraint((int)i);
		constraint->SetNumVelocityStepsOverride(velocity);
		constraint->SetNumPositionStepsOverride(position);
	}
}

void JoltExt_Ragdoll_SetMuscles(JPH_Ragdoll* handle, const float* stiffness, const float* damping, const float* limit, int count)
{
	auto ragdoll = reinterpret_cast<Ragdoll*>(handle);
	const RagdollSettings* settings = ragdoll->GetRagdollSettings();
	for (int bone = 0; bone < count; ++bone)
	{
		int index = settings->GetConstraintIndexForBodyIndex(bone);
		if (index < 0)
			continue;

		TwoBodyConstraint* constraint = ragdoll->GetConstraint(index);
		float k = stiffness[bone];
		if (constraint->GetSubType() == EConstraintSubType::SwingTwist)
		{
			auto joint = static_cast<SwingTwistConstraint*>(constraint);
			Muscle(joint->GetSwingMotorSettings(), k, damping[bone], limit[bone]);
			Muscle(joint->GetTwistMotorSettings(), k, damping[bone], limit[bone]);
			if (k <= 0.0f)
			{
				joint->SetSwingMotorState(EMotorState::Off);
				joint->SetTwistMotorState(EMotorState::Off);
			}
		}
		else if (constraint->GetSubType() == EConstraintSubType::Hinge)
		{
			auto joint = static_cast<HingeConstraint*>(constraint);
			Muscle(joint->GetMotorSettings(), k, damping[bone], limit[bone]);
			if (k <= 0.0f)
				joint->SetMotorState(EMotorState::Off);
		}
	}
}

static std::mutex sInitMutex;
static int sInitCount = 0;

void JoltExt_Init(void)
{
	std::lock_guard<std::mutex> lock(sInitMutex);
	if (sInitCount++ == 0)
	{
		JPH_RegisterDefaultAllocator();
		JPH_CreateFactory();
		JPH_RegisterTypes();
	}
}

void JoltExt_Exit(void)
{
	std::lock_guard<std::mutex> lock(sInitMutex);
	if (--sInitCount == 0)
	{
		JPH_UnregisterTypes();
		JPH_DestroyFactory();
	}
}

JPH_TempAllocator* JoltExt_TempAllocator_Create(uint32_t bytes)
{
	return reinterpret_cast<JPH_TempAllocator*>(new TempAllocatorImpl(bytes));
}

void JoltExt_TempAllocator_Destroy(JPH_TempAllocator* allocator)
{
	delete reinterpret_cast<TempAllocatorImpl*>(allocator);
}
