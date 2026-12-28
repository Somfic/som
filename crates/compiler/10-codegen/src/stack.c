// The calls going on, for `meta::stack`: with `--stack`, each function links a frame of its own in
// while it runs, and says in it where the call it's making is.

typedef struct som_stack_frame {
    // The one that called it.
    struct som_stack_frame* up;
    const char* file;
    const char* function;
    uint32_t line, column;
} som_stack_frame;

#ifdef SOM_STACK_THREADS
static _Thread_local som_stack_frame* som_stack_top;
#else
static som_stack_frame* som_stack_top;
#endif

void* som_stack_up(void* frame) { return frame ? ((som_stack_frame*)frame)->up : som_stack_top; }
uint8_t* som_stack_file(void* frame) { return (uint8_t*)((som_stack_frame*)frame)->file; }
uint8_t* som_stack_function(void* frame) { return (uint8_t*)((som_stack_frame*)frame)->function; }
uint32_t som_stack_line(void* frame) { return ((som_stack_frame*)frame)->line; }
uint32_t som_stack_column(void* frame) { return ((som_stack_frame*)frame)->column; }
