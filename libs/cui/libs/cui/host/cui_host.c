#include "cui_host.h"
#include <stdlib.h>

static cui_texture host_create(void *user, int w, int h, cui_texture_format format, const void *pixels) {
    cui_host *host = user;
    return host->texture_create(host->user, w, h, (int)format, pixels);
}

static void host_update(void *user, cui_texture tex, int x, int y, int w, int h, const void *pixels, int stride) {
    cui_host *host = user;
    host->texture_update(host->user, tex, x, y, w, h, pixels, stride);
}

static void host_destroy(void *user, cui_texture tex) {
    cui_host *host = user;
    host->texture_destroy(host->user, tex);
}

static void host_set_clipboard(void *user, const char *utf8) {
    cui_host *host = user;
    host->set_clipboard(host->user, utf8);
}

static const char *host_get_clipboard(void *user) {
    cui_host *host = user;
    return host->get_clipboard(host->user);
}

static void host_set_cursor(void *user, cui_cursor cursor) {
    cui_host *host = user;
    host->set_cursor(host->user, (int)cursor);
}

static void host_set_text_input_rect(void *user, cui_rect caret) {
    cui_host *host = user;
    host->set_text_input_rect(host->user, caret.x, caret.y, caret.w, caret.h);
}

void cui_host_install(cui_ctx *ui, const cui_host *host) {
    cui_host *copy = malloc(sizeof *copy);
    if (!copy) return;
    *copy = *host;
    cui_renderer_iface renderer = { .user = copy, .texture_create = host_create,
                                    .texture_update = host_update, .texture_destroy = host_destroy };
    cui_set_renderer(ui, &renderer);
    cui_platform_iface platform = { .user = copy, .set_clipboard = host_set_clipboard,
                                    .get_clipboard = host_get_clipboard, .set_cursor = host_set_cursor,
                                    .set_text_input_rect = host_set_text_input_rect };
    cui_set_platform(ui, &platform);
}
