// What `som::parallel` runs its loops on, and `som::task` its tasks: for each, a worker for each core but
// one, started by the first, asleep when there's nothing to do. The thread that asks for a loop works
// on it too, and on nothing else until it's done, so it can always finish it alone: loops inside loops
// end, however many workers are free. A loop in a task is shared among the tasks' workers.
//
// No headers, as the program declares C's functions its own way: what's called is declared under
// names of its own, bound to the library's symbols.

typedef void (*som_threads_work)(void* with, uintptr_t from, uintptr_t to);

typedef struct som_threads_loop {
    // The first item no thread has taken: each takes `piece` of them at a time.
    uintptr_t next;
    // How long the threads were at it, in nanoseconds, added up.
    uint64_t spent;
    uintptr_t len, piece;
    som_threads_work work;
    void* with;
    // The workers on it, changed only with the lock held.
    uintptr_t helpers;
    struct som_threads_loop* below;
} som_threads_loop;

// A task of `som::task`: `work(with)`, which leaves what it makes at `made`. `unstarted(with)` drops what
// it was given, and `unwanted(made)` what it made.
typedef struct som_threads_task {
    void (*work)(void*);
    void (*unstarted)(void*);
    void (*unwanted)(void*);
    void* with;
    void* made;
    int state;
    // Those waiting before and after it.
    struct som_threads_task *before, *after;
} som_threads_task;
enum { SOM_THREADS_WAITING, SOM_THREADS_RUNNING, SOM_THREADS_LEFT, SOM_THREADS_DONE };

// How many loops are being run, and tasks not done: while it's 0, this is the only thread running the
// program's code. Only such a thread takes it from 0. A thread takes its task off once it won't count
// owners again, and whoever reads 0 reads the counts it left.
uintptr_t som_threads_busy;

#define SOM_THREADS_STR2(x) #x
#define SOM_THREADS_STR(x) SOM_THREADS_STR2(x)
#define SOM_THREADS_SYMBOL(name) __asm__(SOM_THREADS_STR(__USER_LABEL_PREFIX__) name)

extern void* som_threads_calloc(uintptr_t, uintptr_t) SOM_THREADS_SYMBOL("calloc");
extern void som_threads_free(void*) SOM_THREADS_SYMBOL("free");

static som_threads_task* som_threads_task_new(void* work, void* unstarted, void* unwanted, void* with, void* made) {
    som_threads_task* task = (som_threads_task*)som_threads_calloc(1, sizeof(som_threads_task));
    if (!task) __builtin_trap();
    task->work = (void (*)(void*))work;
    task->unstarted = (void (*)(void*))unstarted;
    task->unwanted = (void (*)(void*))unwanted;
    task->with = with;
    task->made = made;
    return task;
}

#ifdef __wasm__
// One thread: the web page's.
void som_threads_run(uintptr_t len, void* work, void* with) {
    if (len) ((som_threads_work)work)(with, 0, len);
}
// A task is done when it's first asked after.
void* som_threads_task_start(void* work, void* unstarted, void* unwanted, void* with, void* made) {
    return som_threads_task_new(work, unstarted, unwanted, with, made);
}
void som_threads_task_finish(void* asked) {
    som_threads_task* task = (som_threads_task*)asked;
    if (task->state == SOM_THREADS_WAITING) task->work(task->with);
    task->state = SOM_THREADS_DONE;
}
bool som_threads_task_done(void* task) { som_threads_task_finish(task); return true; }
void som_threads_task_leave(void* asked, bool taken) {
    som_threads_task* task = (som_threads_task*)asked;
    if (task->state == SOM_THREADS_WAITING) task->unstarted(task->with);
    else if (!taken) task->unwanted(task->made);
    som_threads_free(task);
}
#else

static uint64_t som_threads_now(void);

static void som_threads_take_pieces(som_threads_loop* loop) {
    uint64_t since = som_threads_now();
    for (;;) {
        uintptr_t from = __atomic_fetch_add(&loop->next, loop->piece, __ATOMIC_RELAXED);
        if (from >= loop->len) break;
        uintptr_t left = loop->len - from;
        loop->work(loop->with, from, from + (left < loop->piece ? left : loop->piece));
    }
    __atomic_fetch_add(&loop->spent, som_threads_now() - since, __ATOMIC_RELAXED);
}

extern char* som_threads_getenv(const char*) SOM_THREADS_SYMBOL("getenv");
extern int som_threads_atexit(void (*)(void)) SOM_THREADS_SYMBOL("atexit");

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
extern int som_threads_ticks(long long*) SOM_THREADS_SYMBOL("QueryPerformanceCounter");
extern int som_threads_ticks_a_second(long long*) SOM_THREADS_SYMBOL("QueryPerformanceFrequency");
static uint64_t som_threads_now(void) {
    long long ticks, a_second;
    som_threads_ticks(&ticks);
    som_threads_ticks_a_second(&a_second);
    return (uint64_t)((double)ticks * 1e9 / (double)a_second);
}
extern unsigned long som_threads_processors(unsigned short) SOM_THREADS_SYMBOL("GetActiveProcessorCount");
static som_threads_lock som_threads_held;
static som_threads_signal som_threads_done;
#define SOM_THREADS_FOREVER 0xffffffffu
#define SOM_THREADS_ALL_GROUPS 0xffff
#define SOM_THREADS_STACK_IS_RESERVED 0x00010000u
static void som_threads_wait(som_threads_signal* signal) {
    som_threads_sleep(signal, &som_threads_held, SOM_THREADS_FOREVER, 0);
}
static void som_threads_prepare(void) {}
extern void* som_threads_this(void) SOM_THREADS_SYMBOL("GetCurrentThread");
extern int som_threads_priority(void*, int) SOM_THREADS_SYMBOL("SetThreadPriority");
#define SOM_THREADS_BELOW_NORMAL (-1)
static void som_threads_yield_to_frames(void) { som_threads_priority(som_threads_this(), SOM_THREADS_BELOW_NORMAL); }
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
#define SOM_THREADS_UPTIME 8
extern uint64_t som_threads_clock(int) SOM_THREADS_SYMBOL("clock_gettime_nsec_np");
static uint64_t som_threads_now(void) { return som_threads_clock(SOM_THREADS_UPTIME); }
extern int som_threads_quality(unsigned, int) SOM_THREADS_SYMBOL("pthread_set_qos_class_self_np");
#define SOM_THREADS_UTILITY 0x11
static void som_threads_yield_to_frames(void) { som_threads_quality(SOM_THREADS_UTILITY, 0); }
static struct { long signature; char room[8]; } som_threads_prepared = { 0x30B1BCBA, { 0 } };
#else
#define SOM_THREADS_DETACHED 1
#define SOM_THREADS_CORES_ONLINE 84
#define SOM_THREADS_MONOTONIC 1
struct som_threads_time { long seconds, nanoseconds; };
extern int som_threads_clock(int, struct som_threads_time*) SOM_THREADS_SYMBOL("clock_gettime");
static uint64_t som_threads_now(void) {
    struct som_threads_time t;
    som_threads_clock(SOM_THREADS_MONOTONIC, &t);
    return (uint64_t)t.seconds * 1000000000u + (uint64_t)t.nanoseconds;
}
#ifdef __linux__
// There, a thread's own.
extern int som_threads_nice(int, unsigned, int) SOM_THREADS_SYMBOL("setpriority");
static void som_threads_yield_to_frames(void) { som_threads_nice(0, 0, 10); }
#else
static void som_threads_yield_to_frames(void) {}
#endif
static int som_threads_prepared;
#endif
static som_threads_lock som_threads_held;
static som_threads_signal som_threads_done;
static void som_threads_wait(som_threads_signal* signal) { som_threads_sleep(signal, &som_threads_held); }
static void som_threads_init_signals(void);
static void som_threads_init(void) {
    som_threads_lock_init(&som_threads_held, 0);
    som_threads_signal_init(&som_threads_done, 0);
    som_threads_init_signals();
}
static void som_threads_prepare(void) { som_threads_once(&som_threads_prepared, som_threads_init); }
static long som_threads_cores(void) { return som_threads_sysconf(SOM_THREADS_CORES_ONLINE); }
#endif

// As deep as the main thread's: a function that recurses may run on either.
#define SOM_THREADS_STACK (8u << 20)
#define SOM_THREADS_MOST 256

// Workers, and what there is for them to do. Changed only with the lock held.
typedef struct som_threads_pool {
    som_threads_signal asked;
    bool started, yields;
    uintptr_t workers;
    // Those asleep that nothing has asked to wake yet.
    uintptr_t idle;
    // The loops being run, the latest first.
    som_threads_loop* loops;
    // The tasks waiting, in the order they were asked for.
    som_threads_task *first, *last;
} som_threads_pool;
static som_threads_pool som_threads_for_loops, som_threads_for_tasks = { .yields = true };

// The pool whose worker this thread is. The program's own thread is the loops'.
static _Thread_local som_threads_pool* som_threads_own;
// How many tasks are being run, by all threads and, one waited for in another, by this one.
static uintptr_t som_threads_tasks;
static _Thread_local uintptr_t som_threads_tasks_here;
// The program's ending: no worker starts another task.
static bool som_threads_closing;

#ifndef _WIN32
static void som_threads_init_signals(void) {
    som_threads_signal_init(&som_threads_for_loops.asked, 0);
    som_threads_signal_init(&som_threads_for_tasks.asked, 0);
}
#endif

static void som_threads_unlink(som_threads_task* task) {
    *(task->before ? &task->before->after : &som_threads_for_tasks.first) = task->after;
    *(task->after ? &task->after->before : &som_threads_for_tasks.last) = task->before;
}

// Runs `task`, which was waiting. Called and left with the lock held.
static void som_threads_run_task(som_threads_task* task) {
    som_threads_unlink(task);
    __atomic_store_n(&task->state, SOM_THREADS_RUNNING, __ATOMIC_RELAXED);
    som_threads_tasks++;
    som_threads_tasks_here++;
    som_threads_release(&som_threads_held);
    task->work(task->with);
    som_threads_acquire(&som_threads_held);
    if (task->state == SOM_THREADS_LEFT) {
        som_threads_release(&som_threads_held);
        task->unwanted(task->made);
        som_threads_free(task);
        som_threads_acquire(&som_threads_held);
        __atomic_fetch_sub(&som_threads_busy, 1, __ATOMIC_RELEASE);
    } else {
        __atomic_fetch_sub(&som_threads_busy, 1, __ATOMIC_RELEASE);
        // Whoever asked for it may free it from here on.
        __atomic_store_n(&task->state, SOM_THREADS_DONE, __ATOMIC_RELEASE);
    }
    som_threads_tasks_here--;
    som_threads_tasks--;
    som_threads_wake_all(&som_threads_done);
}

static void som_threads_serve(som_threads_pool* pool) {
    som_threads_own = pool;
    if (pool->yields) som_threads_yield_to_frames();
    som_threads_acquire(&som_threads_held);
    for (;;) {
        som_threads_loop* loop = pool->loops;
        while (loop && __atomic_load_n(&loop->next, __ATOMIC_RELAXED) >= loop->len) loop = loop->below;
        if (loop) {
            loop->helpers++;
            som_threads_release(&som_threads_held);
            som_threads_take_pieces(loop);
            som_threads_acquire(&som_threads_held);
            if (--loop->helpers == 0) som_threads_wake_all(&som_threads_done);
        } else if (pool->first && !som_threads_closing) {
            som_threads_run_task(pool->first);
        } else {
            pool->idle++;
            som_threads_wait(&pool->asked);
        }
    }
}

#ifdef _WIN32
static unsigned long som_threads_main(void* pool) { som_threads_serve((som_threads_pool*)pool); return 0; }
static bool som_threads_begin(som_threads_pool* pool) {
    void* thread = som_threads_create(0, SOM_THREADS_STACK, som_threads_main, pool, SOM_THREADS_STACK_IS_RESERVED, 0);
    if (thread) som_threads_close(thread);
    return thread != 0;
}
#else
static void* som_threads_main(void* pool) { som_threads_serve((som_threads_pool*)pool); return 0; }
static bool som_threads_begin(som_threads_pool* pool) {
    void* thread;
    som_threads_attributes how;
    som_threads_attributes_init(&how);
    som_threads_set_stack(&how, SOM_THREADS_STACK);
    som_threads_set_detached(&how, SOM_THREADS_DETACHED);
    return som_threads_create(&thread, &how, som_threads_main, pool) == 0;
}
#endif

// With the lock held. `SOM_THREADS=1` runs every loop on the thread that asks for it, and tasks on one
// of their own.
static void som_threads_start(som_threads_pool* pool) {
    pool->started = true;
    long threads = 0;
    const char* asked = som_threads_getenv("SOM_THREADS");
    for (; asked && *asked >= '0' && *asked <= '9' && threads < SOM_THREADS_MOST; asked++) threads = threads * 10 + (*asked - '0');
    if (threads == 0) threads = som_threads_cores();
    if (threads > SOM_THREADS_MOST) threads = SOM_THREADS_MOST;
    if (pool->yields && threads < 2) threads = 2;
    uintptr_t workers = 0;
    while ((long)workers + 1 < threads && som_threads_begin(pool)) workers++;
    __atomic_store_n(&pool->workers, workers, __ATOMIC_RELAXED);
}

// Leaving the program waits for the tasks being run, but for those that are what leaves it: at the end
// of `main`, or in `exit`, where libraries loaded after the first task have cleaned up already.
void som_threads_close_jobs(void) {
    som_threads_prepare();
    som_threads_acquire(&som_threads_held);
    som_threads_closing = true;
    while (som_threads_tasks > som_threads_tasks_here) som_threads_wait(&som_threads_done);
    som_threads_release(&som_threads_held);
}

void* som_threads_task_start(void* work, void* unstarted, void* unwanted, void* with, void* made) {
    som_threads_task* task = som_threads_task_new(work, unstarted, unwanted, with, made);
    som_threads_pool* pool = &som_threads_for_tasks;
    som_threads_prepare();
    __atomic_fetch_add(&som_threads_busy, 1, __ATOMIC_RELAXED);
    som_threads_acquire(&som_threads_held);
    if (!pool->started) {
        som_threads_atexit(som_threads_close_jobs);
        som_threads_start(pool);
    }
    task->before = pool->last;
    *(pool->last ? &pool->last->after : &pool->first) = task;
    pool->last = task;
    if (pool->idle) {
        pool->idle--;
        som_threads_wake_one(&pool->asked);
    }
    som_threads_release(&som_threads_held);
    return task;
}

/// Gives control back once the task is done. One not started yet is done here, so tasks that wait for
/// others get there with any number of workers.
void som_threads_task_finish(void* asked) {
    som_threads_task* task = (som_threads_task*)asked;
    if (__atomic_load_n(&task->state, __ATOMIC_ACQUIRE) == SOM_THREADS_DONE) return;
    som_threads_acquire(&som_threads_held);
    if (task->state == SOM_THREADS_WAITING) som_threads_run_task(task);
    while (task->state != SOM_THREADS_DONE) som_threads_wait(&som_threads_done);
    som_threads_release(&som_threads_held);
}

bool som_threads_task_done(void* asked) {
    som_threads_task* task = (som_threads_task*)asked;
    // No thread could be started: it's done here.
    if (__atomic_load_n(&som_threads_for_tasks.workers, __ATOMIC_RELAXED) == 0) som_threads_task_finish(task);
    return __atomic_load_n(&task->state, __ATOMIC_ACQUIRE) == SOM_THREADS_DONE;
}

/// Whoever asked for the task doesn't any more, with what it made `taken` or not.
void som_threads_task_leave(void* asked, bool taken) {
    som_threads_task* task = (som_threads_task*)asked;
    som_threads_acquire(&som_threads_held);
    int state = task->state;
    if (state == SOM_THREADS_WAITING) som_threads_unlink(task);
    if (state == SOM_THREADS_RUNNING) __atomic_store_n(&task->state, SOM_THREADS_LEFT, __ATOMIC_RELAXED);
    som_threads_release(&som_threads_held);
    if (state == SOM_THREADS_RUNNING) return;
    if (state == SOM_THREADS_WAITING) {
        task->unstarted(task->with);
        __atomic_fetch_sub(&som_threads_busy, 1, __ATOMIC_RELEASE);
    } else if (!taken) {
        task->unwanted(task->made);
    }
    som_threads_free(task);
}

// How many pieces a loop is cut into for each core: with more than one, a slow core, or a slow
// piece, doesn't hold up the rest.
#define SOM_THREADS_PIECES 4
// In nanoseconds: what has to be left of a loop to wake other cores for, the least each of them is
// woken for, the least a piece takes, and how long items have to take for the clock to be believed.
#define SOM_THREADS_WORTH 30000.0
#define SOM_THREADS_EACH 8000.0
#define SOM_THREADS_LEAST 2000.0
#define SOM_THREADS_BELIEVED 1000
// A loop of this many or fewer that's new is taken to be of large items: trying one first would hold
// up the rest.
#define SOM_THREADS_FEW 32

// What an item of each loop took the last time, by the function that does its items. Only a guess: two
// loops can share a place, and the items can differ.
typedef struct { som_threads_work work; uint64_t cost; } som_threads_seen;
#define SOM_THREADS_SEEN 256
// Costs are kept in 1024ths of a nanosecond.
#define SOM_THREADS_FINE 1024.0
static som_threads_seen som_threads_costs[SOM_THREADS_SEEN];

static void som_threads_remember(som_threads_seen* seen, som_threads_work work, double cost) {
    __atomic_store_n(&seen->work, work, __ATOMIC_RELAXED);
    __atomic_store_n(&seen->cost, (uint64_t)(cost * SOM_THREADS_FINE), __ATOMIC_RELAXED);
}

// The items from `next` on, `cost` nanoseconds each, on every core there's enough of them for. How long
// that took all of them.
static uint64_t som_threads_share(uintptr_t next, uintptr_t len, double cost, som_threads_work work, void* with) {
    uintptr_t left = len - next;
    som_threads_pool* pool = som_threads_own ? som_threads_own : &som_threads_for_loops;
    som_threads_prepare();
    som_threads_acquire(&som_threads_held);
    if (!pool->started) som_threads_start(pool);
    uintptr_t piece = left / ((pool->workers + 1) * SOM_THREADS_PIECES);
    if (cost > 0 && (double)piece * cost < SOM_THREADS_LEAST) piece = (uintptr_t)(SOM_THREADS_LEAST / cost);
    if (piece == 0) piece = 1;
    som_threads_loop loop = { next, 0, len, piece, work, with, 0, pool->loops };
    pool->loops = &loop;
    __atomic_fetch_add(&som_threads_busy, 1, __ATOMIC_RELAXED);
    uintptr_t others = (left - 1) / piece;
    if (cost > 0 && (double)others > (double)left * cost / SOM_THREADS_EACH) others = (uintptr_t)((double)left * cost / SOM_THREADS_EACH);
    if (others >= pool->idle) {
        if (pool->idle) som_threads_wake_all(&pool->asked);
        pool->idle = 0;
    } else {
        pool->idle -= others;
        for (; others; others--) som_threads_wake_one(&pool->asked);
    }
    som_threads_release(&som_threads_held);

    som_threads_take_pieces(&loop);

    som_threads_acquire(&som_threads_held);
    som_threads_loop** at = &pool->loops;
    while (*at != &loop) at = &(*at)->below;
    *at = loop.below;
    while (loop.helpers) som_threads_wait(&som_threads_done);
    __atomic_fetch_sub(&som_threads_busy, 1, __ATOMIC_RELAXED);
    som_threads_release(&som_threads_held);
    return loop.spent;
}

/// Has `work` done for each of the `len` items, and gives control back once it is. On this thread alone,
/// until what's left looks like enough to wake others for.
void som_threads_run(uintptr_t len, void* items, void* with) {
    som_threads_work work = (som_threads_work)items;
    if (len < 2) {
        if (len) work(with, 0, 1);
        return;
    }
    som_threads_seen* seen = &som_threads_costs[((uintptr_t)items >> 4) % SOM_THREADS_SEEN];
    bool known = __atomic_load_n(&seen->work, __ATOMIC_RELAXED) == work;
    double cost = known ? (double)__atomic_load_n(&seen->cost, __ATOMIC_RELAXED) / SOM_THREADS_FINE : 0;
    uint64_t spent = 0;
    uintptr_t done = 0;
    bool share = known ? cost * (double)len >= SOM_THREADS_WORTH : len <= SOM_THREADS_FEW;
    uintptr_t piece = cost > 0 ? (uintptr_t)(SOM_THREADS_BELIEVED / cost) + 1 : 1;
    uint64_t since = share ? 0 : som_threads_now();
    while (!share && done < len) {
        uintptr_t to = piece < len - done ? done + piece : len;
        work(with, done, to);
        done = to;
        piece *= 2;
        spent = som_threads_now() - since;
        if (spent < SOM_THREADS_BELIEVED) continue;
        cost = (double)spent / (double)done;
        share = cost * (double)(len - done) >= SOM_THREADS_WORTH;
    }
    if (done < len) spent += som_threads_share(done, len, cost, work, with);
    som_threads_remember(seen, work, (double)spent / (double)len);
}
#endif
