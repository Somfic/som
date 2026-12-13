# stb_image and stb_image_write as a static library, `build/libstb.a`, for `use extern "stb"`: what
# `packages/image` reads and writes pictures with. som finds this folder, `libs/stb` beside
# `image.som`, and the header and library in it.
#
#   make -C packages/image/libs/stb

CC ?= cc
OPT ?= -O2
CFLAGS := -std=gnu99 $(OPT) -fPIC -ffunction-sections -fdata-sections -I . -w
HEADERS := stb.h vendor/stb/stb_image.h vendor/stb/stb_image_write.h

build/libstb.a: build/obj/stb.o
	@rm -f $@
	ar rcs $@ $^

build/obj/stb.o: stb.c $(HEADERS)
	@mkdir -p $(dir $@)
	$(CC) $(CFLAGS) -c $< -o $@

clean:
	rm -rf build

.PHONY: clean

# For a program built with `som build --target web` (`zig cc`, which som uses for the web too):
# som looks in `-L` directories for a cross build, and for headers beside them in `include/`.
#
#   make -C packages/image/libs/stb web
#   som build --target web -L packages/image/libs/stb/build/web/lib prog
WEB_CC ?= zig cc -target wasm32-wasi
WEB_AR ?= zig ar

web: build/web/lib/libstb.a build/web/include

build/web/lib/libstb.a: build/web/obj/stb.o
	@mkdir -p $(dir $@)
	@rm -f $@
	$(WEB_AR) rcs $@ $^

build/web/obj/stb.o: stb.c $(HEADERS)
	@mkdir -p $(dir $@)
	$(WEB_CC) $(CFLAGS) -c $< -o $@

build/web/include:
	@mkdir -p build/web
	ln -sfn ../.. $@

.PHONY: web
