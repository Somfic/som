// The clock behind `som::time`: nanoseconds from some moment, never going back. No headers, as the
// program declares C's functions its own way: what's called is declared under names of its own,
// bound to the C library's symbols.
#define SOM_CLOCK_STR2(x) #x
#define SOM_CLOCK_STR(x) SOM_CLOCK_STR2(x)
#define SOM_CLOCK_SYMBOL(name) SOM_CLOCK_STR(__USER_LABEL_PREFIX__) name
#ifdef _WIN32
extern int som_clock_qpc(long long*) __asm__(SOM_CLOCK_SYMBOL("QueryPerformanceCounter"));
extern int som_clock_qpf(long long*) __asm__(SOM_CLOCK_SYMBOL("QueryPerformanceFrequency"));
uint64_t som_clock_now(void) {
    long long frequency, count;
    som_clock_qpf(&frequency);
    som_clock_qpc(&count);
    return (uint64_t)((__int128)count * 1000000000 / frequency);
}
#else
struct som_clock_timespec { long long seconds; long nanoseconds; };
#ifdef __wasi__
extern const char som_clock_monotonic __asm__("_CLOCK_MONOTONIC");
extern int som_clock_gettime(const void*, struct som_clock_timespec*) __asm__("clock_gettime");
#define SOM_CLOCK_MONOTONIC ((const void*)&som_clock_monotonic)
#else
extern int som_clock_gettime(long, struct som_clock_timespec*) __asm__(SOM_CLOCK_SYMBOL("clock_gettime"));
#ifdef __APPLE__
// `CLOCK_UPTIME_RAW`: to the nanosecond, where `CLOCK_MONOTONIC` is to the microsecond.
#define SOM_CLOCK_MONOTONIC 8
#else
#define SOM_CLOCK_MONOTONIC 1
#endif
#endif
uint64_t som_clock_now(void) {
    struct som_clock_timespec t;
    som_clock_gettime(SOM_CLOCK_MONOTONIC, &t);
    return (uint64_t)t.seconds * 1000000000u + (uint64_t)t.nanoseconds;
}
#endif
