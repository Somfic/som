/* What `packages/cluster` imports, `use clod`: meshoptimizer's cluster LOD hierarchy (`demo/clusterlod.h`), built in one call and
 * handed back as flat arrays, since som can't take a struct by value in a callback. See `clod.cpp`. */
#ifndef CLOD_H
#define CLOD_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/* A bounding sphere, and the error of the simplification it belongs to, in the mesh's units. */
typedef struct ClodCluster {
    /* The group it is in, a place in `groups`. */
    int group;
    /* The group whose simplifying made it, or -1 for the mesh's own triangles. */
    int refined;
    float x;
    float y;
    float z;
    float radius;
    float error;
    /* Its triangles are `count` indices from `first` in `indices`, which number the mesh's own vertices. */
    unsigned int first;
    unsigned int count;
    unsigned int vertices;
} ClodCluster;

typedef struct ClodGroup {
    /* How many times it was simplified from the mesh. */
    int depth;
    /* Bounds of what it was simplified to: its error is 3.4e38 for a group that wasn't simplified further. */
    float x;
    float y;
    float z;
    float radius;
    float error;
    /* Its clusters are `count` from `first` in `clusters`. */
    unsigned int first;
    unsigned int count;
} ClodGroup;

typedef struct ClodLod {
    ClodCluster* clusters;
    unsigned int cluster_count;
    ClodGroup* groups;
    unsigned int group_count;
    unsigned int* indices;
    unsigned int index_count;
    /* The deepest `depth` and one more. */
    int levels;
} ClodLod;

/* The hierarchy of a mesh of `vertex_count` vertices: `positions` three floats each, `attributes` `attribute_count` floats each (or 0 and
 * null) weighed by `weights`, and the triangles `indices`, with clusters of up to `max_triangles` (4 to 256). `protect` has a bit for each
 * attribute (the first is 1) that may be discontinuous where a seam is: a texture's coordinates. */
ClodLod* clod_build(const void* positions, unsigned int vertex_count, const void* attributes, unsigned int attribute_count, const void* weights, const void* indices, unsigned int index_count, unsigned int max_triangles, unsigned int protect);

void clod_free(ClodLod* lod);

#ifdef __cplusplus
}
#endif

#endif
