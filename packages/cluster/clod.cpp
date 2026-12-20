// meshoptimizer's cluster LOD hierarchy (`demo/clusterlod.h`) behind `clod.h`: `clodBuild` calls back for each group of clusters, and
// each is kept in a flat array here, which som reads.

#include "meshoptimizer.h"

#define CLUSTERLOD_IMPLEMENTATION
#include "clusterlod.h"

#include "clod.h"

#include <stdlib.h>
#include <string.h>
#include <vector>

extern "C" ClodLod* clod_build(const void* positions, unsigned int vertex_count, const void* attributes, unsigned int attribute_count, const void* weights, const void* indices, unsigned int index_count, unsigned int max_triangles, unsigned int protect)
{
	clodConfig config = clodDefaultConfig(max_triangles);

	clodMesh mesh = {};
	mesh.indices = (const unsigned int*)indices;
	mesh.index_count = index_count;
	mesh.vertex_count = vertex_count;
	mesh.vertex_positions = (const float*)positions;
	mesh.vertex_positions_stride = sizeof(float) * 3;
	mesh.vertex_attributes = (const float*)attributes;
	mesh.vertex_attributes_stride = sizeof(float) * attribute_count;
	mesh.attribute_weights = (const float*)weights;
	mesh.attribute_count = attribute_count;
	mesh.attribute_protect_mask = protect;

	std::vector<ClodCluster> clusters;
	std::vector<ClodGroup> groups;
	std::vector<unsigned int> out_indices;
	int levels = 0;

	clodBuild(config, mesh, [&](clodGroup group, const clodCluster* in, size_t count) -> int {
		int id = int(groups.size());

		ClodGroup g = {};
		g.depth = group.depth;
		g.x = group.simplified.center[0];
		g.y = group.simplified.center[1];
		g.z = group.simplified.center[2];
		g.radius = group.simplified.radius;
		g.error = group.simplified.error;
		g.first = (unsigned int)clusters.size();
		g.count = (unsigned int)count;
		groups.push_back(g);
		if (group.depth + 1 > levels)
			levels = group.depth + 1;

		for (size_t i = 0; i < count; ++i)
		{
			ClodCluster c = {};
			c.group = id;
			c.refined = in[i].refined;
			c.x = in[i].bounds.center[0];
			c.y = in[i].bounds.center[1];
			c.z = in[i].bounds.center[2];
			c.radius = in[i].bounds.radius;
			c.error = in[i].bounds.error;
			c.first = (unsigned int)out_indices.size();
			c.count = (unsigned int)in[i].index_count;
			c.vertices = (unsigned int)in[i].vertex_count;
			out_indices.insert(out_indices.end(), in[i].indices, in[i].indices + in[i].index_count);
			clusters.push_back(c);
		}
		return id;
	});

	ClodLod* lod = (ClodLod*)calloc(1, sizeof(ClodLod));
	lod->cluster_count = (unsigned int)clusters.size();
	lod->clusters = (ClodCluster*)malloc(sizeof(ClodCluster) * (clusters.size() + 1));
	memcpy(lod->clusters, clusters.data(), sizeof(ClodCluster) * clusters.size());
	lod->group_count = (unsigned int)groups.size();
	lod->groups = (ClodGroup*)malloc(sizeof(ClodGroup) * (groups.size() + 1));
	memcpy(lod->groups, groups.data(), sizeof(ClodGroup) * groups.size());
	lod->index_count = (unsigned int)out_indices.size();
	lod->indices = (unsigned int*)malloc(sizeof(unsigned int) * (out_indices.size() + 1));
	memcpy(lod->indices, out_indices.data(), sizeof(unsigned int) * out_indices.size());
	lod->levels = levels;
	return lod;
}

extern "C" void clod_free(ClodLod* lod)
{
	if (!lod)
		return;
	free(lod->clusters);
	free(lod->groups);
	free(lod->indices);
	free(lod);
}
