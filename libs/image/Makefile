# stb_image and stb_image_write as a static library, `build/libstb_image.a`, for `use extern "stb_image"`: what `libs/image` reads and writes
# pictures with.
#
#   make -C libs/image
#
# `flake.nix` puts `build/` on `LIBRARY_PATH` and `c/` on `CPATH`, where som looks.

CC ?= cc
OPT ?= -O2
CFLAGS := -std=gnu99 $(OPT) -fPIC -ffunction-sections -fdata-sections -I c -w

build/libstb_image.a: build/obj/image.o
	@rm -f $@
	ar rcs $@ $^

build/obj/image.o: c/image.c c/image.h c/stb_image.h c/stb_image_write.h
	@mkdir -p $(dir $@)
	$(CC) $(CFLAGS) -c $< -o $@

clean:
	rm -rf build

.PHONY: clean

# For a program built with `som build --target web` (`zig cc`, which som uses for the web too):
# som looks in `-L` directories for a cross build, and for headers beside them in `include/`.
#
#   make -C libs/image web
#   som build --target web -L libs/image/build/web/lib prog
WEB_CC ?= zig cc -target wasm32-wasi
WEB_AR ?= zig ar

web: build/web/lib/libstb_image.a build/web/include

build/web/lib/libstb_image.a: build/web/obj/image.o
	@mkdir -p $(dir $@)
	@rm -f $@
	$(WEB_AR) rcs $@ $^

build/web/obj/image.o: c/image.c c/image.h c/stb_image.h c/stb_image_write.h
	@mkdir -p $(dir $@)
	$(WEB_CC) $(CFLAGS) -c $< -o $@

build/web/include:
	@mkdir -p build/web
	ln -sfn ../../c $@

.PHONY: web
