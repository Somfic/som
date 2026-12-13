# stb_image and stb_image_write, vendored

`stb_image.h` v2.30 and `stb_image_write.h` v1.16 from https://github.com/nothings/stb, as they are in
`packages/cui/libs/cui/third_party` (each library keeps its own copy, so neither needs the other). Public
domain, or MIT where that isn't possible (the end of each header says both).

`stb.h` and `stb.c` are ours: the first is the one header som imports, the second compiles
both implementations once.
