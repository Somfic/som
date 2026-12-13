# stb_image and stb_image_write, vendored

`stb_image.h` v2.30 and `stb_image_write.h` v1.16 from https://github.com/nothings/stb at
`013ac3beddff3dbffafd5177e7972067cd2b5083` (2024-05-31), public domain, or MIT where that isn't
possible (the end of each header says both).

They aren't in the repository: `vendor` in `packages/image/@package.som` fetches that commit and links it
at `vendor/stb/` here (`packages/cui/libs/cui/third_party` keeps a copy of its own). To update, change
the commit there.

`stb.h` and `stb.c` are ours: the first is the one header som imports, the second compiles
both implementations once.
