// What a program built with `som run --hot` swaps its shaders' sources with. Each function giving a
// shader's source gives the one it was built with, and notes it under the shader's name the first time
// (`som_hot_wgsl`). A host asks `som_hot_current` (`shader::current`) for what to load each time it draws,
// given the source it has, the first or one swapped in since: the newest swapped in for that shader,
// if `som run` has written one into the folder `$SOM_HOT` names, and null otherwise. `som run` writes
// `<name>.wgsl`, then the count of swaps so far into `generation`; a shader's source is read again once
// that's changed. Each time one is, it's said on standard error: `swapped in main.shade`.
//
// A source is a `string`'s block: its count, length and capacity, then the bytes and a zero. One read
// from a file is never freed, and its count says so, as a literal's does: a host keeps its pipelines by
// where their source is, so a new source is a new pipeline, and the old one stays.
//
// No headers, as the program declares C's functions its own way: what's called is declared under
// names of its own, bound to the library's symbols.

#define SOM_HOT_STR2(x) #x
#define SOM_HOT_STR(x) SOM_HOT_STR2(x)
#define SOM_HOT_SYMBOL(name) __asm__(SOM_HOT_STR(__USER_LABEL_PREFIX__) name)

#ifdef __wasm__
void* som_hot_wgsl(struct som_hot_slot* slot, const char* name, void* text) {
    (void)slot; (void)name;
    return text;
}
void* som_hot_current(uint8_t* source) {
    (void)source;
    return 0;
}
#else
extern char* som_hot_getenv(const char*) SOM_HOT_SYMBOL("getenv");
extern void* som_hot_fopen(const char*, const char*) SOM_HOT_SYMBOL("fopen");
extern uintptr_t som_hot_fread(void*, uintptr_t, uintptr_t, void*) SOM_HOT_SYMBOL("fread");
extern int som_hot_fclose(void*) SOM_HOT_SYMBOL("fclose");
extern void* som_hot_realloc(void*, uintptr_t) SOM_HOT_SYMBOL("realloc");
extern void som_hot_free(void*) SOM_HOT_SYMBOL("free");
#ifdef _WIN32
extern unsigned long long som_hot_ticks(void) SOM_HOT_SYMBOL("GetTickCount64");
extern int som_hot_write(int, const void*, unsigned) SOM_HOT_SYMBOL("_write");
static uint64_t som_hot_second(void) { return som_hot_ticks() / 1000; }
#else
extern long som_hot_time(long*) SOM_HOT_SYMBOL("time");
extern long som_hot_write(int, const void*, uintptr_t) SOM_HOT_SYMBOL("write");
static uint64_t som_hot_second(void) { return (uint64_t)som_hot_time(0); }
#endif

// The bytes of a block, after its three words.
#define SOM_HOT_HEADER (3 * sizeof(uintptr_t))

// 0 until `$SOM_HOT` is looked at, then 1 if it names no folder, 2 if it does.
static int som_hot_state;
static const char* som_hot_dir;
// How many swaps the folder's `generation` said there were when last read, and the second it was.
static uint64_t som_hot_generation;
static uint64_t som_hot_looked;

// Each source given or read, by where its bytes are, and the shader it's of: a host that keeps the one
// swapped in asks after it next time. Open addressing, by the address.
#define SOM_HOT_ROOM 4096
static struct { const void* bytes; struct som_hot_slot* slot; } som_hot_table[SOM_HOT_ROOM];

static int som_hot_on(void) {
    if (som_hot_state == 0) {
        som_hot_dir = som_hot_getenv("SOM_HOT");
        som_hot_state = som_hot_dir && *som_hot_dir ? 2 : 1;
    }
    return som_hot_state == 2;
}

static uintptr_t som_hot_place(const void* bytes) {
    uint64_t h = (uint64_t)(uintptr_t)bytes;
    h ^= h >> 17;
    h *= 0x9E3779B97F4A7C15ull;
    return (uintptr_t)((h >> 7) % SOM_HOT_ROOM);
}

// Notes that the source whose bytes are at `bytes` is of the shader `slot` keeps.
static void som_hot_note(const void* bytes, struct som_hot_slot* slot) {
    for (uintptr_t i = som_hot_place(bytes), tries = 0; tries < SOM_HOT_ROOM; i = (i + 1) % SOM_HOT_ROOM, tries++) {
        if (som_hot_table[i].bytes == bytes) return;
        if (!som_hot_table[i].bytes) {
            som_hot_table[i].bytes = bytes;
            som_hot_table[i].slot = slot;
            return;
        }
    }
}

// The shader the source whose bytes are at `bytes` is of, if it's noted.
static struct som_hot_slot* som_hot_of(const void* bytes) {
    for (uintptr_t i = som_hot_place(bytes), tries = 0; tries < SOM_HOT_ROOM; i = (i + 1) % SOM_HOT_ROOM, tries++) {
        if (!som_hot_table[i].bytes) return 0;
        if (som_hot_table[i].bytes == bytes) return som_hot_table[i].slot;
    }
    return 0;
}

// The file `name` (and `suffix`) in the folder, read whole, after `before` bytes left for a header,
// and followed by a zero. Null if there's none. `*len` is how many bytes it has.
static uint8_t* som_hot_read(const char* name, const char* suffix, uintptr_t before, uintptr_t* len) {
    char path[4096];
    uintptr_t n = 0;
    for (const char* parts[3] = { som_hot_dir, "/", name }, **p = parts; p < parts + 3; p++)
        for (const char* c = *p; *c && n < sizeof path - 32; c++) path[n++] = *c;
    for (const char* c = suffix; *c && n < sizeof path - 1; c++) path[n++] = *c;
    path[n] = 0;
    void* file = som_hot_fopen(path, "rb");
    if (!file) return 0;
    uintptr_t capacity = 1 << 16, used = 0;
    uint8_t* block = (uint8_t*)som_hot_realloc(0, before + capacity + 1);
    for (;;) {
        if (!block) break;
        uintptr_t got = som_hot_fread(block + before + used, 1, capacity - used, file);
        used += got;
        if (used < capacity) break;
        capacity *= 2;
        block = (uint8_t*)som_hot_realloc(block, before + capacity + 1);
    }
    som_hot_fclose(file);
    if (!block) return 0;
    block[before + used] = 0;
    *len = used;
    return block;
}

// Says on standard error that `name` was swapped in: `swapped in main.shade`.
static void som_hot_say(const char* name) {
    char line[512];
    uintptr_t n = 0;
    for (const char* parts[3] = { "swapped in ", name, "\n" }, **p = parts; p < parts + 3; p++)
        for (const char* c = *p; *c && n < sizeof line - 2; c++) line[n++] = *c;
    if (line[n - 1] != '\n') line[n++] = '\n';
    som_hot_write(2, line, (unsigned)n);
}

void* som_hot_wgsl(struct som_hot_slot* slot, const char* name, void* text) {
    if (slot->name || !som_hot_on()) return text;
    slot->name = name;
    som_hot_note((uint8_t*)text + SOM_HOT_HEADER, slot);
    return text;
}

void* som_hot_current(uint8_t* source) {
    if (!som_hot_on()) return 0;
    struct som_hot_slot* slot = som_hot_of(source);
    if (!slot) return 0;
    // Asked each time a shader is drawn: the folder is looked at once a second.
    uint64_t second = som_hot_second();
    if (second != som_hot_looked) {
        som_hot_looked = second;
        uintptr_t len = 0;
        uint8_t* count = som_hot_read("generation", "", 0, &len);
        if (count) {
            uint64_t generation = 0;
            for (uintptr_t i = 0; i < len && count[i] >= '0' && count[i] <= '9'; i++)
                generation = generation * 10 + (uint64_t)(count[i] - '0');
            som_hot_generation = generation;
            som_hot_free(count);
        }
    }
    if (slot->seen != som_hot_generation) {
        slot->seen = som_hot_generation;
        uintptr_t len = 0;
        uintptr_t* block = (uintptr_t*)som_hot_read(slot->name, ".wgsl", SOM_HOT_HEADER, &len);
        if (block) {
            block[0] = UINTPTR_MAX;
            block[1] = len;
            block[2] = len;
            slot->text = block;
            som_hot_note((uint8_t*)block + SOM_HOT_HEADER, slot);
            som_hot_say(slot->name);
        }
    }
    return slot->text;
}
#endif
