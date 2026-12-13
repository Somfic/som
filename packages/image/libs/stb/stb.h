/* What `packages/image` imports, `use extern "stb"`: stb_image's decoders and stb_image_write's PNG writer, as one header
 * because som imports one header for a library. */
#include "vendor/stb/stb_image.h"
#include "vendor/stb/stb_image_write.h"
