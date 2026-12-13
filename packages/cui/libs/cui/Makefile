# CUI's core as a static library, `build/libcui.a`, for `use extern "cui"`: the components and
# layout, with no window or renderer of its own (som's `packages/wgpu` is both). What CMake's
# `CUI_CORE_SOURCES` is, less the OpenGL renderer and the app layer, and less the Arabic
# text shaping, `CUI_TEXT_SHAPING`, which is off by default.
#
#   make -C packages/cui/libs/cui -j
#
# som finds this folder, `libs/cui` beside `cui.som`, and the header and library in it.

CC ?= cc
OPT ?= -O2
CFLAGS := -std=gnu99 $(OPT) -fPIC -ffunction-sections -fdata-sections -DCUI_BUILDING \
	-I include -I src -I third_party -I host -w

SOURCES := $(filter-out src/cui_bidi.c src/cui_shape.c, $(wildcard src/*.c)) src/render/cui_render_sw.c host/cui_host.c
OBJECTS := $(patsubst %.c, build/obj/%.o, $(SOURCES))

build/libcui.a: $(OBJECTS)
	@rm -f $@
	ar rcs $@ $(OBJECTS)

build/obj/%.o: %.c $(wildcard src/*.h include/cui/*.h)
	@mkdir -p $(dir $@)
	$(CC) $(CFLAGS) -c $< -o $@

clean:
	rm -rf build

.PHONY: clean

# For a program built with `som build --target web`: the same library for WebAssembly, by `zig cc`
# (which som uses for the web too), without the software renderer, which wants threads.
# som looks in `-L` directories for a cross build, and for headers beside them in `include/`:
#
#   make -C packages/cui/libs/cui web
#   som run --target web -L packages/cui/libs/cui/build/web/lib -L packages/image/libs/stb/build/web/lib example/cui
WEB_CC ?= zig cc -target wasm32-wasi
WEB_AR ?= zig ar
WEB_OBJECTS := $(patsubst %.c, build/web/obj/%.o, $(filter-out src/render/cui_render_sw.c, $(SOURCES)))

web: build/web/lib/libcui.a build/web/include

build/web/lib/libcui.a: $(WEB_OBJECTS)
	@mkdir -p $(dir $@)
	@rm -f $@
	$(WEB_AR) rcs $@ $(WEB_OBJECTS)

build/web/obj/%.o: %.c $(wildcard src/*.h include/cui/*.h)
	@mkdir -p $(dir $@)
	$(WEB_CC) $(CFLAGS) -c $< -o $@

# `cui/cui.h` and `cui_host.h`, which are in two places in the source.
build/web/include:
	@mkdir -p $@
	ln -sfn ../../../include/cui $@/cui
	ln -sfn ../../../host/cui_host.h $@/cui_host.h

.PHONY: web
