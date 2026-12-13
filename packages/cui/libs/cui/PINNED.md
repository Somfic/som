# CUI, vendored

From https://github.com/yappologistic/CUI at `0b8113f89134d5fc6771d4e97c1be76959261a81`
(2026-12-03), MIT licensed (`LICENSE`).

Only the library is here: `include/`, `src/` and `third_party/`. The window backends
(`src/platform`), the OpenGL, Vulkan, Direct3D and Metal renderers, the examples, tests and
docs are left out, since `packages/wgpu` is the window and the renderer. The files are as upstream
has them; to update, copy those three folders over again.

Four things are not upstream's. `host/` (`cui_host.h`, `cui_host.c`) is the callbacks of a host written in
som, which som's compiler can't give CUI as it wants them: a function returning `()` is C's `som_unit`
(a byte), not `void`, and WebAssembly stops a call through a pointer of another signature. And the
last lines of `include/cui/cui.h` `#include "cui_host.h"`, so that one import of the header brings in
both, with the enums' constants (som reads those only from the header it's given). Copying `include/`
over again for an update means adding that include back.

And `cui_dock_panel_opts` has a `transparent` (`src/cui_dock.c`'s `cui_dock_panel_begin_ex`): a panel with no
fill behind its content, for a game's view drawn under the user interface. An update keeps those lines.

And `cui_prop_enum_pair_ex` (`src/cui_tools.c`, declared after `cui_prop_enum_ex`): an inspector row with a
second, narrower list beside the first, for a setting and its quality. An update keeps it.
