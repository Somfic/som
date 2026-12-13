/* What `packages/jolt/jolt.som` imports, `use extern "jolt" from "jolt/jolt.h"`: joltc, Jolt's C interface,
 * and ours, `jolt_ext.h`, as one header because som imports one header for a library. It's in a folder
 * of its own so that som takes the `#define`s and enums of the headers it includes as the library's. */
#include "joltc.h"
#include "jolt_ext.h"
