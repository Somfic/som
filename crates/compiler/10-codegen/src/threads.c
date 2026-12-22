// What `som::par` runs its loops on: a worker for each core but one, started by the first loop,
// asleep between loops. The thread that asks for a loop works on it too, and on nothing else until
// it's done, so it can always finish it alone: loops inside loops end, however many workers are free.
//
// No headers, as the program declares C's functions its own way: what's called is declared under
// names of its own, bound to the library's symbols.

typedef void (*som_threads_work)(void* with, uintptr_t from, uintptr_t to);

typedef struct som_threads_loop {
    // The first item no thread has taken: each takes `piece` of them at a time.
    uintptr_t next;
    uintptr_t len, piece;
    som_threads_work work;
    void* with;
    // The workers on it, changed only with the lock held.
    uintptr_t helpers;
    struct som_threads_loop* below;
} som_threads_loop;

// How many loops are being run: while it's 0, this is the only thread running the program's code. It
// changes from and to 0 only on that thread, with none of the others on a loop.
uintptr_t som_threads_busy;

static void som_threads_take_pieces(som_threads_loop* loop) {
    for (;;) {
        uintptr_t from = __atomic_fetch_add(&loop->next, loop->piece, __ATOMIC_RELAXED);
        if (from >= loop->len) return;
        uintptr_t left = loop->len - from;
        loop->work(loop->with, from, from + (left < loop->piece ? left : loop->piece));
    }
}

#ifdef __wasm__
// One thread: the web page's.
void som_threads_run(uintptr_t len, uintptr_t smallest, void* work, void* with) {
    if (len) ((som_threads_work)work)(with, 0, len);
}
#else

#define SOM_THREADS_STR2(x) #x
#define SOM_THREADS_STR(x) SOM_THREADS_STR2(x)
#define SOM_THREADS_SYMBOL(name) __asm__(SOM_THREADS_STR(__USER_LABEL_PREFIX__) name)

extern char* som_threads_getenv(const char*) SOM_THREADS_SYMBOL("getenv");

#ifdef _WIN32
typedef struct { void* held; } som_threads_lock;
typedef struct { void* waiting; } som_threads_signal;
extern void som_threads_acquire(som_threads_lock*) SOM_THREADS_SYMBOL("AcquireSRWLockExclusive");
extern void som_threads_release(som_threads_lock*) SOM_THREADS_SYMBOL("ReleaseSRWLockExclusive");
extern int som_threads_sleep(som_threads_signal*, som_threads_lock*, unsigned long, unsigned long) SOM_THREADS_SYMBOL("SleepConditionVariableSRW");
extern void som_threads_wake_one(som_threads_signal*) SOM_THREADS_SYMBOL("WakeConditionVariable");
extern void som_threads_wake_all(som_threads_signal*) SOM_THREADS_SYMBOL("WakeAllConditionVariable");
extern void* som_threads_create(void*, uintptr_t, unsigned long (*)(void*), void*, unsigned long, unsigned long*) SOM_THREADS_SYMBOL("CreateThread");
extern int som_threads_close(void*) SOM_THREADS_SYMBOL("CloseHandle");
extern unsigned long som_threads_processors(unsigned short) SOM_THREADS_SYMBOL("GetActiveProcessorCount");
static som_threads_lock som_threads_held;
static som_threads_signal som_threads_asked, som_threads_done;
#define SOM_THREADS_FOREVER 0xffffffffu
#define SOM_THREADS_ALL_GROUPS 0xffff
#define SOM_THREADS_STACK_IS_RESERVED 0x00010000u
static void som_threads_wait(som_threads_signal* signal) {
    som_threads_sleep(signal, &som_threads_held, SOM_THREADS_FOREVER, 0);
}
static void som_threads_prepare(void) {}
static long som_threads_cores(void) { return (long)som_threads_processors(SOM_THREADS_ALL_GROUPS); }
#else
// Room for any system's: 64 bytes is the most one takes.
typedef struct { _Alignas(16) char room[128]; } som_threads_lock;
typedef som_threads_lock som_threads_signal;
typedef som_threads_lock som_threads_attributes;
extern int som_threads_lock_init(som_threads_lock*, const void*) SOM_THREADS_SYMBOL("pthread_mutex_init");
extern int som_threads_acquire(som_threads_lock*) SOM_THREADS_SYMBOL("pthread_mutex_lock");
extern int som_threads_release(som_threads_lock*) SOM_THREADS_SYMBOL("pthread_mutex_unlock");
extern int som_threads_signal_init(som_threads_signal*, const void*) SOM_THREADS_SYMBOL("pthread_cond_init");
extern int som_threads_sleep(som_threads_signal*, som_threads_lock*) SOM_THREADS_SYMBOL("pthread_cond_wait");
extern int som_threads_wake_one(som_threads_signal*) SOM_THREADS_SYMBOL("pthread_cond_signal");
extern int som_threads_wake_all(som_threads_signal*) SOM_THREADS_SYMBOL("pthread_cond_broadcast");
extern int som_threads_attributes_init(som_threads_attributes*) SOM_THREADS_SYMBOL("pthread_attr_init");
extern int som_threads_set_stack(som_threads_attributes*, uintptr_t) SOM_THREADS_SYMBOL("pthread_attr_setstacksize");
extern int som_threads_set_detached(som_threads_attributes*, int) SOM_THREADS_SYMBOL("pthread_attr_setdetachstate");
extern int som_threads_create(void**, const som_threads_attributes*, void* (*)(void*), void*) SOM_THREADS_SYMBOL("pthread_create");
extern int som_threads_once(void*, void (*)(void)) SOM_THREADS_SYMBOL("pthread_once");
extern long som_threads_sysconf(int) SOM_THREADS_SYMBOL("sysconf");
#ifdef __APPLE__
#define SOM_THREADS_DETACHED 2
#define SOM_THREADS_CORES_ONLINE 58
static struct { long signature; char room[8]; } som_threads_prepared = { 0x30B1BCBA, { 0 } };
#else
#define SOM_THREADS_DETACHED 1
#define SOM_THREADS_CORES_ONLINE 84
static int som_threads_prepared;
#endif
static som_threads_lock som_threads_held;
static som_threads_signal som_threads_asked, som_threads_done;
static void som_threads_wait(som_threads_signal* signal) { som_threads_sleep(signal, &som_threads_held); }
static void som_threads_init(void) {
    som_threads_lock_init(&som_threads_held, 0);
    som_threads_signal_init(&som_threads_asked, 0);
    som_threads_signal_init(&som_threads_done, 0);
}
static void som_threads_prepare(void) { som_threads_once(&som_threads_prepared, som_threads_init); }
static long som_threads_cores(void) { return som_threads_sysconf(SOM_THREADS_CORES_ONLINE); }
#endif

// As deep as the main thread's: a function that recurses may run on either.
#define SOM_THREADS_STACK (8u << 20)
#define SOM_THREADS_MOST 256

static bool som_threads_started;
static uintptr_t som_threads_workers;
// Those asleep that no loop has asked to wake yet, changed only with the lock held.
static uintptr_t som_threads_idle;
// The loops being run, the latest first.
static som_threads_loop* som_threads_loops;

static void som_threads_serve(void) {
    som_threads_acquire(&som_threads_held);
    for (;;) {
        som_threads_loop* loop = som_threads_loops;
        while (loop && __atomic_load_n(&loop->next, __ATOMIC_RELAXED) >= loop->len) loop = loop->below;
        if (!loop) {
            som_threads_idle++;
            som_threads_wait(&som_threads_asked);
            continue;
        }
        loop->helpers++;
        som_threads_release(&som_threads_held);
        som_threads_take_pieces(loop);
        som_threads_acquire(&som_threads_held);
        if (--loop->helpers == 0) som_threads_wake_all(&som_threads_done);
    }
}

#ifdef _WIN32
static unsigned long som_threads_main(void* unused) { som_threads_serve(); return 0; }
static bool som_threads_begin(void) {
    void* thread = som_threads_create(0, SOM_THREADS_STACK, som_threads_main, 0, SOM_THREADS_STACK_IS_RESERVED, 0);
    if (thread) som_threads_close(thread);
    return thread != 0;
}
#else
static void* som_threads_main(void* unused) { som_threads_serve(); return 0; }
static bool som_threads_begin(void) {
    void* thread;
    som_threads_attributes how;
    som_threads_attributes_init(&how);
    som_threads_set_stack(&how, SOM_THREADS_STACK);
    som_threads_set_detached(&how, SOM_THREADS_DETACHED);
    return som_threads_create(&thread, &how, som_threads_main, 0) == 0;
}
#endif

// With the lock held. `SOM_THREADS=1` runs every loop on the thread that asks for it.
static void som_threads_start(void) {
    som_threads_started = true;
    long threads = 0;
    const char* asked = som_threads_getenv("SOM_THREADS");
    for (; asked && *asked >= '0' && *asked <= '9' && threads < SOM_THREADS_MOST; asked++) threads = threads * 10 + (*asked - '0');
    if (threads == 0) threads = som_threads_cores();
    if (threads > SOM_THREADS_MOST) threads = SOM_THREADS_MOST;
    while ((long)som_threads_workers + 1 < threads && som_threads_begin()) som_threads_workers++;
}

// How many pieces a loop is cut into for each core: with more than one, a slow core, or a slow
// piece, doesn't hold up the rest.
#define SOM_THREADS_PIECES 4

/// Has `work` done for each of the `len` items, in pieces of at least `smallest`, and gives control
/// back once all are.
void som_threads_run(uintptr_t len, uintptr_t smallest, void* work, void* with) {
    if (smallest == 0) smallest = 1;
    if (len <= smallest) {
        if (len) ((som_threads_work)work)(with, 0, len);
        return;
    }
    som_threads_prepare();
    som_threads_acquire(&som_threads_held);
    if (!som_threads_started) som_threads_start();
    uintptr_t workers = som_threads_workers;
    if (workers == 0) {
        som_threads_release(&som_threads_held);
        ((som_threads_work)work)(with, 0, len);
        return;
    }
    uintptr_t piece = len / ((workers + 1) * SOM_THREADS_PIECES);
    if (piece < smallest) piece = smallest;
    som_threads_loop loop = { 0, len, piece, (som_threads_work)work, with, 0, som_threads_loops };
    som_threads_loops = &loop;
    __atomic_fetch_add(&som_threads_busy, 1, __ATOMIC_RELAXED);
    uintptr_t others = (len - 1) / piece;
    if (others >= som_threads_idle) {
        if (som_threads_idle) som_threads_wake_all(&som_threads_asked);
        som_threads_idle = 0;
    } else {
        som_threads_idle -= others;
        for (; others; others--) som_threads_wake_one(&som_threads_asked);
    }
    som_threads_release(&som_threads_held);

    som_threads_take_pieces(&loop);

    som_threads_acquire(&som_threads_held);
    som_threads_loop** at = &som_threads_loops;
    while (*at != &loop) at = &(*at)->below;
    *at = loop.below;
    while (loop.helpers) som_threads_wait(&som_threads_done);
    __atomic_fetch_sub(&som_threads_busy, 1, __ATOMIC_RELAXED);
    som_threads_release(&som_threads_held);
}
#endif
