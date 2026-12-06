/* What a host that isn't C gives CUI: its callbacks, kept together and called through C.
 *
 * CUI's renderer and platform hooks are C function pointers, several of them `void`. A function
 * som writes that returns `()` is C's `som_unit`, a byte, not `void`: on x86 and arm that makes
 * no difference to a call through a `void` pointer, but WebAssembly checks a call's whole
 * signature and stops. Here each callback returns `int32_t`, which som's functions can as well,
 * and the `void` ones CUI wants are written in C, calling them.
 *
 * Not part of CUI: this folder is the host's. */
#ifndef CUI_HOST_H
#define CUI_HOST_H

#include <stdint.h>
#include <cui/cui.h>

typedef struct cui_host {
    void *user;                                     /* given back to each */
    uintptr_t (*texture_create)(void *user, int width, int height, int format, const void *pixels);
    int32_t (*texture_update)(void *user, uintptr_t texture, int x, int y, int width, int height,
                              const void *pixels, int stride);
    int32_t (*texture_destroy)(void *user, uintptr_t texture);
    int32_t (*set_clipboard)(void *user, const char *utf8);
    const char *(*get_clipboard)(void *user);
    int32_t (*set_cursor)(void *user, int cursor);
    int32_t (*set_text_input_rect)(void *user, float x, float y, float width, float height);
} cui_host;

/* Makes `ui` draw and ask the window through `host`'s callbacks. `host` is copied. */
CUI_API void cui_host_install(cui_ctx *ui, const cui_host *host);

#endif
