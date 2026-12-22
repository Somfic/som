//! `--profile`: each function of the program, the standard library's too, timed. Its body is
//! emitted as `f__body`, and `f` is a wrapper that tells the runtime below when it starts and
//! ends, so every way out of the body is counted, and the C compiler can still inline the
//! body into it. Nothing of this is emitted without `--profile`.
//!
//! A program with threads (`Mir::threaded`) has each time its own calls: what they ran is added up
//! for the report, and each has a track of its own in the trace.
//!
//! At exit, the runtime writes a trace of the calls that took a while, for
//! <https://ui.perfetto.dev>: to `$SOM_PROFILE_TRACE`, or `profile.json`. Run by `som run`, it
//! writes what it measured to `$SOM_PROFILE_REPORT`, for `som run` to show; otherwise it
//! prints the functions that took longest, by their own time, itself.

use crate::Emitter;
use som_mir::{FuncId, Function};

/// The runtime: no headers, as the program declares C's functions its own way; what it
/// calls is declared under names of its own, bound to the C library's symbols.
const RUNTIME: &str = r#"
#define SOM_PROFILE_STR2(x) #x
#define SOM_PROFILE_STR(x) SOM_PROFILE_STR2(x)
#define SOM_PROFILE_SYMBOL(name) SOM_PROFILE_STR(__USER_LABEL_PREFIX__) name
extern int som_profile_atexit(void (*)(void)) __asm__(SOM_PROFILE_SYMBOL("atexit"));
extern int som_profile_snprintf(char*, unsigned long, const char*, ...) __asm__(SOM_PROFILE_SYMBOL("snprintf"));
extern char* som_profile_getenv(const char*) __asm__(SOM_PROFILE_SYMBOL("getenv"));
extern void* som_profile_fopen(const char*, const char*) __asm__(SOM_PROFILE_SYMBOL("fopen"));
extern int som_profile_fputs(const char*, void*) __asm__(SOM_PROFILE_SYMBOL("fputs"));
extern int som_profile_fclose(void*) __asm__(SOM_PROFILE_SYMBOL("fclose"));
extern int som_profile_fflush(void*) __asm__(SOM_PROFILE_SYMBOL("fflush"));
#ifdef _WIN32
extern int som_profile_write(int, const void*, unsigned int) __asm__(SOM_PROFILE_SYMBOL("_write"));
extern int som_profile_qpc(long long*) __asm__(SOM_PROFILE_SYMBOL("QueryPerformanceCounter"));
extern int som_profile_qpf(long long*) __asm__(SOM_PROFILE_SYMBOL("QueryPerformanceFrequency"));
uint64_t som_profile_now(void) {
    static long long frequency;
    long long count;
    if (!frequency) som_profile_qpf(&frequency);
    som_profile_qpc(&count);
    return (uint64_t)((__int128)count * 1000000000 / frequency);
}
#else
extern long som_profile_write(int, const void*, unsigned long) __asm__(SOM_PROFILE_SYMBOL("write"));
struct som_profile_timespec { long long seconds; long nanoseconds; };
#ifdef __wasi__
extern const char som_profile_monotonic __asm__("_CLOCK_MONOTONIC");
extern int som_profile_clock_gettime(const void*, struct som_profile_timespec*) __asm__("clock_gettime");
#define SOM_PROFILE_MONOTONIC ((const void*)&som_profile_monotonic)
#else
extern int som_profile_clock_gettime(long, struct som_profile_timespec*) __asm__(SOM_PROFILE_SYMBOL("clock_gettime"));
#ifdef __APPLE__
// `CLOCK_UPTIME_RAW`: to the nanosecond, where `CLOCK_MONOTONIC` is to the microsecond.
#define SOM_PROFILE_MONOTONIC 8
#else
#define SOM_PROFILE_MONOTONIC 1
#endif
#endif
uint64_t som_profile_now(void) {
    struct som_profile_timespec t;
    som_profile_clock_gettime(SOM_PROFILE_MONOTONIC, &t);
    return (uint64_t)t.seconds * 1000000000u + (uint64_t)t.nanoseconds;
}
#endif

typedef struct { uint64_t calls, self, total; uint32_t active; } som_profile_site;
/// A call going on: since when, how long the calls it made took, and how many calls were made
/// under it, each of which cost it the timing's own time.
typedef struct { uint32_t site, node; uint64_t start, children, below; } som_profile_frame;
/// A function as called by way of one path of calls: the call tree, flame graphs are drawn
/// from. The root, node 0, is no call.
typedef struct { uint32_t site, parent, child, sibling, active; uint64_t calls, self, total; } som_profile_node;
#define SOM_PROFILE_MAX_NODES 65536
/// A call, or with `SOM_PROFILE_GPU` in its site, a pass on the GPU.
typedef struct { uint32_t site, depth; uint64_t start, length; } som_profile_event;
#define SOM_PROFILE_GPU 0x80000000u
#define SOM_PROFILE_MAX_GPU 1024
/// A shader's passes: named by where it's written. Those timed, how long they took and by how
/// many threads, what each thread is (`pixel`, `element`) and what kind of shader it is (`fragment`,
/// `compute`); and all it ran, timed or not, by how
/// many. With what it counted, if it did:
/// the calls and loops it ran, and what each counter counts.
typedef struct { char* name; const char* each; const char* stage; uint64_t passes, total, threads, ran, all_threads; uint64_t* tallies; char** tallied; uint32_t tally_count; } som_profile_pass;
#define SOM_PROFILE_MAX_TALLIES 64
static som_profile_pass som_profile_passes[SOM_PROFILE_MAX_GPU];
static uint32_t som_profile_pass_count;

/// Calls that take at least this long, in nanoseconds, go into the trace.
#define SOM_PROFILE_TRACED 20000
#define SOM_PROFILE_MAX_EVENTS 2000000
#define SOM_PROFILE_MAX_DEPTH 4096

static uint32_t som_profile_count;
static const char* const* som_profile_names;
static const char* const* som_profile_places;
/// What one thread of the program ran: each writes only its own, and the report adds the others'
/// to the main one's.
typedef struct som_profile_thread {
    som_profile_site* sites;
    som_profile_node* nodes;
    uint32_t node_count, depth;
    som_profile_event* events;
    uint32_t event_count;
    /// How long it was in calls, timing and all.
    uint64_t busy;
    struct som_profile_thread* next;
    som_profile_frame stack[SOM_PROFILE_MAX_DEPTH];
} som_profile_thread;
static som_profile_thread som_profile_main;
/// The other threads that ran something.
static som_profile_thread* som_profile_others;
#ifdef SOM_PROFILE_THREADS
static _Thread_local som_profile_thread* som_profile_here;
#else
static som_profile_thread* som_profile_here;
#endif
/// The main thread's, and all of them's once they're added up.
#define som_profile_sites som_profile_main.sites
#define som_profile_nodes som_profile_main.nodes
#define som_profile_node_count som_profile_main.node_count
#define som_profile_stack som_profile_main.stack
#define som_profile_depth som_profile_main.depth
#define som_profile_events som_profile_main.events
#define som_profile_event_count som_profile_main.event_count
static uint64_t som_profile_began;
/// The frames the program showed, if it says (see `som_profile_frame_shown`), and when the
/// first and last ended.
static uint64_t som_profile_frames, som_profile_first_frame, som_profile_last_frame;
/// What timing a call adds to the call itself, and to the one making it: taken off each.
static uint64_t som_profile_cost_inside, som_profile_cost_outside;

static void som_profile_make(som_profile_thread* t) {
    // One site more, uncounted, for measuring what timing costs.
    t->sites = __builtin_calloc(som_profile_count + 1, sizeof(som_profile_site));
    t->events = __builtin_malloc(sizeof(som_profile_event) * SOM_PROFILE_MAX_EVENTS);
    t->nodes = __builtin_calloc(SOM_PROFILE_MAX_NODES, sizeof(som_profile_node));
    t->node_count = 1;
}

/// A thread's first call.
static som_profile_thread* som_profile_join(void) {
    som_profile_thread* t = __builtin_calloc(1, sizeof(som_profile_thread));
    som_profile_make(t);
    t->next = __atomic_load_n(&som_profile_others, __ATOMIC_RELAXED);
    while (!__atomic_compare_exchange_n(&som_profile_others, &t->next, t, 0, __ATOMIC_RELEASE, __ATOMIC_RELAXED)) {}
    som_profile_here = t;
    return t;
}

/// The call of `site` by `parent` in `t`'s call tree, or with no room left `parent`: it's then
/// counted in the one making it.
static uint32_t som_profile_child(som_profile_thread* t, uint32_t parent, uint32_t site) {
    uint32_t node = t->nodes[parent].child;
    while (node && t->nodes[node].site != site) node = t->nodes[node].sibling;
    if (node) return node;
    if (t->node_count >= SOM_PROFILE_MAX_NODES) return parent;
    node = t->node_count++;
    t->nodes[node] = (som_profile_node){ site, parent, 0, t->nodes[parent].child };
    t->nodes[parent].child = node;
    return node;
}

static void som_profile_enter(uint32_t site) {
    som_profile_thread* t = som_profile_here;
    if (!t) t = som_profile_join();
    uint32_t depth = t->depth++;
    if (depth >= SOM_PROFILE_MAX_DEPTH) return;
    t->sites[site].active++;
    uint32_t node = som_profile_child(t, depth > 0 ? t->stack[depth - 1].node : 0, site);
    t->nodes[node].active++;
    t->stack[depth] = (som_profile_frame){ site, node, som_profile_now(), 0, 0 };
}

static void som_profile_leave(uint32_t site) {
    uint64_t now = som_profile_now();
    som_profile_thread* t = som_profile_here;
    uint32_t depth = --t->depth;
    if (depth >= SOM_PROFILE_MAX_DEPTH) return;
    som_profile_frame* frame = &t->stack[depth];
    uint64_t raw = now - frame->start;
    uint64_t timing = som_profile_cost_inside + frame->below * som_profile_cost_outside;
    uint64_t length = raw > timing ? raw - timing : 0;
    if (length < frame->children) length = frame->children;
    som_profile_site* s = &t->sites[site];
    s->calls++;
    s->self += length - frame->children;
    // A function called within itself: its total is the outermost call's.
    if (--s->active == 0) s->total += length;
    som_profile_node* n = &t->nodes[frame->node];
    n->calls++;
    n->self += length - frame->children;
    if (--n->active == 0) n->total += length;
    if (depth > 0) {
        t->stack[depth - 1].children += length;
        t->stack[depth - 1].below += frame->below + 1;
    } else {
        t->busy += raw;
    }
    // The trace is as it happened, timing and all, so calls stay inside the one that made them.
    if (raw >= SOM_PROFILE_TRACED && t->event_count < SOM_PROFILE_MAX_EVENTS) {
        t->events[t->event_count++] = (som_profile_event){ site, depth, frame->start - som_profile_began, raw };
    }
}

/// Adds what the other threads ran to what the main one did, by function and by path of calls.
/// How long they were at it.
static uint64_t som_profile_add_up(void) {
    uint64_t busy = 0;
    uint32_t* same = __builtin_calloc(SOM_PROFILE_MAX_NODES, sizeof(uint32_t));
    for (som_profile_thread* t = __atomic_load_n(&som_profile_others, __ATOMIC_ACQUIRE); t; t = t->next) {
        busy += t->busy;
        for (uint32_t i = 0; i < som_profile_count; i++) {
            som_profile_sites[i].calls += t->sites[i].calls;
            som_profile_sites[i].self += t->sites[i].self;
            som_profile_sites[i].total += t->sites[i].total;
        }
        // A parent is made before what it calls.
        for (uint32_t i = 1; i < t->node_count; i++) {
            som_profile_node* n = &t->nodes[i];
            uint32_t to = same[i] = som_profile_child(&som_profile_main, same[n->parent], n->site);
            som_profile_nodes[to].calls += n->calls;
            som_profile_nodes[to].self += n->self;
            som_profile_nodes[to].total += n->total;
        }
    }
    __builtin_free(same);
    return busy;
}

/// A frame of the program's shown: its passes on the GPU are told per frame too.
void som_profile_frame_shown(void) {
    uint64_t now = som_profile_now();
    if (som_profile_frames++ == 0) som_profile_first_frame = now;
    som_profile_last_frame = now;
}

/// The shader whose WGSL is `wgsl`, by its number among those seen: its name is its first
/// line, `// main.som:144`, without the `// `. `SOM_PROFILE_MAX_GPU` once there's no room.
static uint32_t som_profile_pass_of(uint8_t* wgsl) {
    const char* line = (const char*)wgsl;
    if (line[0] == '/' && line[1] == '/') line += 2;
    while (*line == ' ') line++;
    unsigned long n = 0;
    while (line[n] && line[n] != '\n') n++;
    uint32_t at = 0;
    for (; at < som_profile_pass_count; at++) {
        const char* name = som_profile_passes[at].name;
        unsigned long i = 0;
        while (i < n && name[i] == line[i]) i++;
        if (i == n && name[n] == 0) return at;
    }
    if (at >= SOM_PROFILE_MAX_GPU) return SOM_PROFILE_MAX_GPU;
    char* name = __builtin_malloc(n + 1);
    for (unsigned long i = 0; i < n; i++) name[i] = line[i];
    name[n] = 0;
    // What each of its threads is, `// each: pixel`, and what kind of shader it is,
    // `// stage: fragment`, among the comments at the top.
    const char* each = "thread";
    const char* stage = "shader";
    for (const char* at = (const char*)wgsl; at[0] == '/' && at[1] == '/';) {
        static const char said[] = "// each: ";
        unsigned long i = 0;
        while (said[i] && at[i] == said[i]) i++;
        if (!said[i]) {
            if (at[i] == 'p') each = "pixel";
            else if (at[i] == 'e') each = "element";
        }
        static const char staged[] = "// stage: ";
        i = 0;
        while (staged[i] && at[i] == staged[i]) i++;
        if (!staged[i]) {
            if (at[i] == 'f') stage = "fragment";
            else if (at[i] == 'c') stage = "compute";
            else if (at[i] == 'v') stage = "vertex";
        }
        while (*at && *at != '\n') at++;
        if (*at) at++;
    }
    som_profile_passes[som_profile_pass_count++] = (som_profile_pass){ name, each, stage, 0, 0, 0, 0, 0, 0, 0, 0 };
    return at;
}

/// A pass of the shader whose WGSL is `wgsl`, run by `threads` threads (0 if it isn't known),
/// from `start` to `end` by the GPU's clock: `first` by it is `sent` by this one.
void som_profile_gpu(uint8_t* wgsl, uint64_t threads, uint64_t sent, uint64_t first, uint64_t start, uint64_t end) {
    uint32_t at = som_profile_pass_of(wgsl);
    if (at == SOM_PROFILE_MAX_GPU) return;
    uint64_t length = end > start ? end - start : 0;
    som_profile_passes[at].passes++;
    som_profile_passes[at].total += length;
    som_profile_passes[at].threads += threads;
    som_profile_passes[at].ran++;
    som_profile_passes[at].all_threads += threads;
    if (som_profile_event_count < SOM_PROFILE_MAX_EVENTS && sent >= som_profile_began) {
        uint64_t when = sent - som_profile_began + (start > first ? start - first : 0);
        som_profile_events[som_profile_event_count++] =
            (som_profile_event){ at | SOM_PROFILE_GPU, 0, when, length };
    }
}

/// A pass of the shader whose WGSL is `wgsl`, by `threads` threads, that wasn't timed: counted
/// still, so what one takes is told per frame.
void som_profile_gpu_untimed(uint8_t* wgsl, uint64_t threads) {
    uint32_t at = som_profile_pass_of(wgsl);
    if (at == SOM_PROFILE_MAX_GPU) return;
    som_profile_passes[at].ran++;
    som_profile_passes[at].all_threads += threads;
}

/// Bytes copied between the program and the GPU: by what they were, `buffers` or `uniforms`,
/// sent or read back, and the call that copied them, a node of the call tree. Each kind is
/// named by a string that lives as long as the program.
typedef struct { const char* what; uint32_t back, node; uint64_t bytes, times; } som_profile_transfer_kind;
#define SOM_PROFILE_MAX_TRANSFERS 256
static som_profile_transfer_kind som_profile_transfers[SOM_PROFILE_MAX_TRANSFERS];
static uint32_t som_profile_transfer_count;

/// `bytes` of `what` copied to the GPU, or back from it if `back`, by the call that called
/// `som::profile::sent` or `read_back`, which call this.
void som_profile_transfer(uint8_t* what, uint32_t back, uint64_t bytes) {
    const char* name = (const char*)what;
    uint32_t depth = som_profile_depth < SOM_PROFILE_MAX_DEPTH ? som_profile_depth : SOM_PROFILE_MAX_DEPTH;
    uint32_t node = depth > 1 ? som_profile_stack[depth - 2].node : 0;
    uint32_t at = 0;
    for (; at < som_profile_transfer_count; at++) {
        som_profile_transfer_kind* k = &som_profile_transfers[at];
        if (k->back != back || k->node != node) continue;
        unsigned long i = 0;
        while (k->what[i] && k->what[i] == name[i]) i++;
        if (k->what[i] == name[i]) break;
    }
    if (at == som_profile_transfer_count) {
        if (at >= SOM_PROFILE_MAX_TRANSFERS) return;
        som_profile_transfers[som_profile_transfer_count++] = (som_profile_transfer_kind){ name, back, node, 0, 0 };
    }
    som_profile_transfers[at].bytes += bytes;
    som_profile_transfers[at].times++;
}

/// `bytes` as a size to read: `12.3 MB`.
static void som_profile_size(char* into, unsigned long room, double bytes) {
    if (bytes >= 1e9) som_profile_snprintf(into, room, "%.2f GB", bytes / 1e9);
    else if (bytes >= 1e6) som_profile_snprintf(into, room, "%.2f MB", bytes / 1e6);
    else if (bytes >= 1e3) som_profile_snprintf(into, room, "%.1f kB", bytes / 1e3);
    else som_profile_snprintf(into, room, "%.0f B", bytes);
}

/// What the shader whose WGSL is `wgsl` counted since it last said, from `tallies[at]` on:
/// the calls and loops it ran, each counter's said at the top of its WGSL, a line for each,
/// `// count: fn radiance main.som:150`.
void som_profile_gpu_tallies(uint8_t* wgsl, void* counted, uint64_t at) {
    uint32_t* tallies = counted;
    uint32_t pass = som_profile_pass_of(wgsl);
    if (pass == SOM_PROFILE_MAX_GPU) return;
    som_profile_pass* p = &som_profile_passes[pass];
    if (!p->tallies) {
        p->tallies = __builtin_calloc(SOM_PROFILE_MAX_TALLIES, sizeof(uint64_t));
        p->tallied = __builtin_calloc(SOM_PROFILE_MAX_TALLIES, sizeof(char*));
        static const char said[] = "// count: ";
        const unsigned long prefix = sizeof said - 1;
        // The comments at the top, until the code.
        for (const char* line = (const char*)wgsl; line[0] == '/' && line[1] == '/';) {
            unsigned long n = 0;
            while (line[n] && line[n] != '\n') n++;
            unsigned long i = 0;
            while (i < prefix && i < n && line[i] == said[i]) i++;
            if (i == prefix && p->tally_count < SOM_PROFILE_MAX_TALLIES) {
                char* label = __builtin_malloc(n - prefix + 1);
                for (unsigned long j = prefix; j < n; j++) label[j - prefix] = line[j];
                label[n - prefix] = 0;
                p->tallied[p->tally_count++] = label;
            }
            line += n;
            if (*line) line++;
        }
    }
    for (uint32_t k = 0; k < p->tally_count; k++) p->tallies[k] += tallies[at + k];
}

static void som_profile_print(const char* text) {
    unsigned long n = 0;
    while (text[n]) n++;
    som_profile_write(2, text, n);
}

/// `text` in a JSON string, quoted.
static void som_profile_json(void* file, const char* text) {
    char one[2] = { 0, 0 };
    som_profile_fputs("\"", file);
    for (; *text; text++) {
        if (*text == '"' || *text == '\\') som_profile_fputs("\\", file);
        one[0] = *text;
        som_profile_fputs(one, file);
    }
    som_profile_fputs("\"", file);
}

/// Writes the trace, giving where it went, or nothing if it couldn't.
static const char* som_profile_trace(void) {
    const char* path = som_profile_getenv("SOM_PROFILE_TRACE");
    if (!path || !*path) path = "profile.json";
    void* file = som_profile_fopen(path, "w");
    if (!file) return 0;
    char line[160];
    som_profile_fputs("{\"displayTimeUnit\":\"ms\",\"traceEvents\":[\n", file);
    // The program's calls on a track of their own: the GPU's passes get another.
    som_profile_fputs("{\"name\":\"process_name\",\"ph\":\"M\",\"pid\":1,\"args\":{\"name\":\"program\"}},\n", file);
    som_profile_fputs("{\"name\":\"thread_name\",\"ph\":\"M\",\"pid\":1,\"tid\":1,\"args\":{\"name\":\"CPU\"}}", file);
    if (som_profile_pass_count > 0) {
        som_profile_fputs(",\n{\"name\":\"thread_name\",\"ph\":\"M\",\"pid\":1,\"tid\":2,\"args\":{\"name\":\"GPU\"}}", file);
    }
    // The GPU's is 2.
    int track = 1;
    for (som_profile_thread* t = &som_profile_main; t; t = t == &som_profile_main ? som_profile_others : t->next) {
        if (track > 1) {
            som_profile_snprintf(line, sizeof line,
                ",\n{\"name\":\"thread_name\",\"ph\":\"M\",\"pid\":1,\"tid\":%d,\"args\":{\"name\":\"CPU %d\"}}", track, track - 1);
            som_profile_fputs(line, file);
        }
        for (uint32_t i = 0; i < t->event_count; i++) {
            som_profile_event* e = &t->events[i];
            int gpu = (e->site & SOM_PROFILE_GPU) != 0;
            uint32_t site = e->site & ~SOM_PROFILE_GPU;
            som_profile_fputs(",\n{\"name\":", file);
            if (gpu) {
                som_profile_json(file, som_profile_passes[site].name);
                som_profile_fputs(",\"cat\":\"gpu\"", file);
            } else {
                som_profile_json(file, som_profile_names[site]);
                som_profile_fputs(",\"cat\":\"cpu\",\"args\":{\"at\":", file);
                som_profile_json(file, som_profile_places[site]);
                som_profile_fputs("}", file);
            }
            som_profile_snprintf(line, sizeof line,
                ",\"ph\":\"X\",\"pid\":1,\"tid\":%d,\"ts\":%.3f,\"dur\":%.3f}",
                gpu ? 2 : track, e->start / 1000.0, e->length / 1000.0);
            som_profile_fputs(line, file);
        }
        track += track == 1 ? 2 : 1;
    }
    som_profile_fputs("\n]}\n", file);
    som_profile_fclose(file);
    return path;
}

/// What was measured, for `som run` to show, to `path`: a line for each thing, its fields
/// apart by tabs, names last. Nodes are numbered from 1 in the order they're in, and a parent
/// of 0 is the root. What a shader counted follows the shader, a line for each counter.
static int som_profile_write_report(const char* path, uint64_t whole, uint64_t timing, const char* trace) {
    void* file = som_profile_fopen(path, "w");
    if (!file) return 0;
    char line[160];
    som_profile_snprintf(line, sizeof line, "whole\t%llu\t%llu\n",
        (unsigned long long)whole, (unsigned long long)timing);
    som_profile_fputs(line, file);
    if (som_profile_frames > 0) {
        som_profile_snprintf(line, sizeof line, "frames\t%llu\t%llu\n", (unsigned long long)som_profile_frames,
            (unsigned long long)(som_profile_last_frame - som_profile_first_frame));
        som_profile_fputs(line, file);
    }
    if (trace) {
        som_profile_fputs("trace\t", file);
        som_profile_fputs(trace, file);
        som_profile_fputs("\n", file);
    }
    for (uint32_t i = 0; i < som_profile_count; i++) {
        som_profile_site* s = &som_profile_sites[i];
        som_profile_snprintf(line, sizeof line, "site\t%llu\t%llu\t%llu\t",
            (unsigned long long)s->calls, (unsigned long long)s->self, (unsigned long long)s->total);
        som_profile_fputs(line, file);
        som_profile_fputs(som_profile_names[i], file);
        som_profile_fputs("\t", file);
        som_profile_fputs(som_profile_places[i], file);
        som_profile_fputs("\n", file);
    }
    for (uint32_t i = 1; i < som_profile_node_count; i++) {
        som_profile_node* n = &som_profile_nodes[i];
        som_profile_snprintf(line, sizeof line, "node\t%u\t%u\t%llu\t%llu\t%llu\n",
            n->parent, n->site, (unsigned long long)n->calls, (unsigned long long)n->self,
            (unsigned long long)n->total);
        som_profile_fputs(line, file);
    }
    for (uint32_t i = 0; i < som_profile_transfer_count; i++) {
        som_profile_transfer_kind* k = &som_profile_transfers[i];
        som_profile_snprintf(line, sizeof line, "transfer\t%u\t%llu\t%llu\t%u\t%s\n", k->back,
            (unsigned long long)k->bytes, (unsigned long long)k->times, k->node, k->what);
        som_profile_fputs(line, file);
    }
    for (uint32_t i = 0; i < som_profile_pass_count; i++) {
        som_profile_pass* p = &som_profile_passes[i];
        som_profile_snprintf(line, sizeof line, "gpu\t%llu\t%llu\t%llu\t%llu\t%llu\t%s\t%s\t",
            (unsigned long long)p->passes, (unsigned long long)p->total, (unsigned long long)p->threads,
            (unsigned long long)p->ran, (unsigned long long)p->all_threads, p->each, p->stage);
        som_profile_fputs(line, file);
        som_profile_fputs(p->name, file);
        som_profile_fputs("\n", file);
        for (uint32_t k = 0; k < p->tally_count; k++) {
            som_profile_snprintf(line, sizeof line, "count\t%llu\t", (unsigned long long)p->tallies[k]);
            som_profile_fputs(line, file);
            som_profile_fputs(p->tallied[k], file);
            som_profile_fputs("\n", file);
        }
    }
    som_profile_fclose(file);
    return 1;
}

/// The trace, and what was measured for `som run`, or the functions that took longest, by
/// their own time.
static void som_profile_report(void) {
    uint64_t whole = som_profile_now() - som_profile_began;
    // What the program printed first, then this.
    som_profile_fflush(0);
    // With other threads, all the time each was at it.
    whole += som_profile_add_up();
    uint64_t calls = 0;
    for (uint32_t i = 0; i < som_profile_count; i++) calls += som_profile_sites[i].calls;
    // Each call's timing makes the program slower by about this; the times below are without it.
    uint64_t timing = calls * som_profile_cost_outside;
    const char* trace = som_profile_trace();
    const char* report = som_profile_getenv("SOM_PROFILE_REPORT");
    if (report && *report && som_profile_write_report(report, whole, timing, trace)) return;
    uint32_t* order = __builtin_malloc(sizeof(uint32_t) * (som_profile_count + 1));
    uint32_t shown = 0;
    for (uint32_t i = 0; i < som_profile_count; i++) {
        if (som_profile_sites[i].calls == 0) continue;
        // Insertion, by own time: few functions are ever called.
        uint32_t at = shown++;
        while (at > 0 && som_profile_sites[order[at - 1]].self < som_profile_sites[i].self) {
            order[at] = order[at - 1];
            at--;
        }
        order[at] = i;
    }
    uint64_t work = whole > timing ? whole - timing : 0;
    char line[512];
    som_profile_snprintf(line, sizeof line,
        "\nprofile: %.1f ms in all, about %.1f ms of it timing %llu calls of %u functions\n\n",
        whole / 1e6, timing / 1e6, (unsigned long long)calls, shown);
    som_profile_print(line);
    som_profile_print("     own ms    own %   total ms        calls  function\n");
    for (uint32_t r = 0; r < shown && r < 30; r++) {
        som_profile_site* s = &som_profile_sites[order[r]];
        som_profile_snprintf(line, sizeof line, "%11.2f %7.1f%% %10.2f %12llu  %s  %s\n",
            s->self / 1e6, work ? 100.0 * s->self / work : 0.0, s->total / 1e6,
            (unsigned long long)s->calls, som_profile_names[order[r]], som_profile_places[order[r]]);
        som_profile_print(line);
    }
    if (shown > 30) {
        som_profile_snprintf(line, sizeof line, "  … and %u more\n", shown - 30);
        som_profile_print(line);
    }
    if (som_profile_pass_count > 0) {
        som_profile_print("\n     gpu ms   per pass       passes  shader\n");
        // By time, as the functions are; the trace still names them by where they are.
        uint32_t by_time[SOM_PROFILE_MAX_GPU];
        for (uint32_t a = 0; a < som_profile_pass_count; a++) {
            uint32_t b = a;
            while (b > 0 && som_profile_passes[by_time[b - 1]].total < som_profile_passes[a].total) {
                by_time[b] = by_time[b - 1];
                b--;
            }
            by_time[b] = a;
        }
        for (uint32_t a = 0; a < som_profile_pass_count; a++) {
            som_profile_pass* p = &som_profile_passes[by_time[a]];
            som_profile_snprintf(line, sizeof line, "%11.2f %10.3f %12llu  %s\n",
                p->total / 1e6, p->passes ? p->total / 1e6 / p->passes : 0.0,
                (unsigned long long)p->passes, p->name);
            som_profile_print(line);
        }
    }
    if (som_profile_transfer_count > 0) {
        // Per frame, if it showed them, as that's what's sent again and again.
        uint64_t frames = som_profile_frames > 1 ? som_profile_frames : 1;
        som_profile_print(som_profile_frames > 1
            ? "\n   per frame      times  copied\n" : "\n      bytes      times  copied\n");
        for (uint32_t i = 0; i < som_profile_transfer_count; i++) {
            som_profile_transfer_kind* k = &som_profile_transfers[i];
            char size[32];
            som_profile_size(size, sizeof size, (double)k->bytes / frames);
            uint32_t site = som_profile_nodes[k->node].site;
            const char* by = k->node ? som_profile_names[site] : "the program";
            som_profile_snprintf(line, sizeof line, "%11s %10.1f  %s %s, by %s\n", size,
                (double)k->times / frames, k->back ? "back from the GPU:" : "to the GPU:", k->what, by);
            som_profile_print(line);
        }
    }
    if (trace) {
        som_profile_snprintf(line, sizeof line, "\ntrace: %s (open it in https://ui.perfetto.dev)\n", trace);
        som_profile_print(line);
    }
}

static void som_profile_start(uint32_t count, const char* const* names, const char* const* places) {
    som_profile_count = count;
    som_profile_names = names;
    som_profile_places = places;
    som_profile_make(&som_profile_main);
    som_profile_here = &som_profile_main;
    // A call of nothing, timed many times: what each call is longer for being timed, and
    // what the one around it is.
    enum { TIMES = 20000 };
    som_profile_enter(count);
    for (int i = 0; i < TIMES; i++) {
        som_profile_enter(count);
        som_profile_leave(count);
    }
    uint64_t inside = som_profile_sites[count].self;
    som_profile_stack[0].children = 0;
    som_profile_stack[0].below = 0;
    uint64_t before = som_profile_stack[0].start;
    uint64_t after = som_profile_now();
    som_profile_depth = 0;
    som_profile_sites[count] = (som_profile_site){ 0 };
    som_profile_event_count = 0;
    som_profile_main.busy = 0;
    for (uint32_t i = 0; i < som_profile_node_count; i++) som_profile_nodes[i] = (som_profile_node){ 0 };
    som_profile_node_count = 1;
    som_profile_cost_inside = inside / TIMES;
    som_profile_cost_outside = (after - before) / TIMES;
    som_profile_began = som_profile_now();
    som_profile_atexit(som_profile_report);
}
"#;

/// What every name of the runtime starts with: no function of the program's is given one that
/// does, though `som::profile::frame` would be `som_profile_frame` otherwise.
pub(crate) const PREFIX: &str = "som_profile_";

/// What the body of a function is emitted as, when its name goes to the wrapper.
pub(crate) const BODY_SUFFIX: &str = "__body";

impl Emitter<'_> {
    /// Whether `func` is timed: with `--profile`, and if a pattern is given, its name holds it.
    pub(crate) fn profiled(&self, func: &Function) -> bool {
        self.profiling && self.mir.profiled(&func.name)
    }

    pub(crate) fn profile_runtime(&mut self) {
        if self.mir.threaded {
            self.line("#define SOM_PROFILE_THREADS");
        }
        self.line(RUNTIME);
    }

    /// `f`, timing `f__body`: called with the same arguments, giving back what it gives.
    pub(crate) fn profile_wrapper(&mut self, id: FuncId, func: &Function, signature: &str, params: &[String]) {
        let site = self.profile_sites.len();
        self.profile_sites.push((func.name.clone(), place(func)));
        let name = self.func_name(id).to_string();
        let args = params.join(", ");
        self.line(format!("{signature} {{"));
        self.line(format!("    som_profile_enter({site});"));
        let ret = self.ret_ty(func);
        if ret == "void" {
            self.line(format!("    {name}{BODY_SUFFIX}({args});"));
            self.line(format!("    som_profile_leave({site});"));
        } else {
            self.line(format!("    {ret} som_result = {name}{BODY_SUFFIX}({args});"));
            self.line(format!("    som_profile_leave({site});"));
            self.line("    return som_result;");
        }
        self.line("}");
        self.line("");
    }

    /// The names and places of the functions timed, and the call that starts timing, for `main`.
    pub(crate) fn profile_start(&mut self) {
        let quote = |s: &str| crate::runtime::c_string(s.as_bytes());
        let names: Vec<String> = self.profile_sites.iter().map(|(n, _)| quote(n)).collect();
        let places: Vec<String> = self.profile_sites.iter().map(|(_, p)| quote(p)).collect();
        let count = self.profile_sites.len();
        self.line(format!(
            "static const char* const som_profile_site_names[] = {{ {} }};",
            if names.is_empty() { "0".into() } else { names.join(", ") }
        ));
        self.line(format!(
            "static const char* const som_profile_site_places[] = {{ {} }};",
            if places.is_empty() { "0".into() } else { places.join(", ") }
        ));
        self.line(format!(
            "static void som_profile_begin(void) {{ som_profile_start({count}, som_profile_site_names, som_profile_site_places); }}"
        ));
    }
}

/// Where `func` is written: `main.som:12`.
fn place(func: &Function) -> String {
    let file = std::path::Path::new(func.span.source.identifier())
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!("{file}:{}", func.span.start.line)
}
