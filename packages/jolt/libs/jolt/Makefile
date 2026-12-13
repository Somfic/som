# Jolt Physics and joltc (its C interface) as one static library, `build/libjolt.a`, for
# `use extern "jolt" from "jolt/jolt.h"`, with our own small C++ extension (`ext/`) for what joltc
# can't give a language that has no C++ callbacks. Compiled the way Jolt's CMake builds a release
# (no exceptions, no RTTI, no asserts, no object streams), for any x86-64 with SSE4.2: not the AVX
# its CMake turns on.
#
#   make -C packages/jolt/libs/jolt -j
#
# som finds this folder, `libs/jolt` beside `jolt.som`, and the header and library in it. Jolt is
# C++ and som links with a C compiler, so the `link` files here name what else the program is
# linked with: the C++ runtime.

CXX ?= c++
OPT ?= -O2
ARCH ?= $(if $(filter x86_64 amd64,$(shell uname -m)),-msse4.2 -mpopcnt,)

# These have to be the same for every file that includes Jolt's headers, or classes differ in size.
DEFS := -DNDEBUG -DJPH_DEBUG_RENDERER
CXXFLAGS := -std=c++17 $(OPT) $(ARCH) -fPIC -fno-exceptions -fno-rtti -ffp-contract=off \
	-ffunction-sections -fdata-sections -fvisibility=hidden -w $(DEFS) -I . -I include/jolt

SOURCES := $(shell find Jolt -name '*.cpp') joltc/joltc.cpp ext/jolt_ext.cpp
OBJECTS := $(patsubst %.cpp, build/obj/%.o, $(SOURCES))

build/libjolt.a: $(OBJECTS)
	@rm -f $@
	ar rcs $@ $(OBJECTS)

build/obj/%.o: %.cpp $(wildcard include/jolt/*.h)
	@mkdir -p $(dir $@)
	$(CXX) $(CXXFLAGS) -c $< -o $@

clean:
	rm -rf build

.PHONY: clean
