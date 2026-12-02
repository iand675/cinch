#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <pthread.h>
#include <limits.h>

extern void *cinch_alloc_ctor(int64_t, int64_t);
extern void *cinch_alloc_ctor_8(int64_t);
extern void *cinch_alloc_ctor_16(int64_t);
extern void *cinch_alloc_ctor_24(int64_t);
extern void *cinch_alloc_shaped(int64_t, int64_t, int64_t);
extern void *cinch_alloc_ctor_desc(int64_t, const uint64_t *);
extern void *cinch_alloc_shaped_desc(int64_t, int64_t, const uint64_t *);
extern int64_t cinch_arena_enter_phase(int64_t);
extern int64_t cinch_arena_exit_phase(int64_t);
extern void cinch_reclaim_enable(void);
extern void cinch_free(int64_t);

static const uint64_t ctor_descriptor[] = {300, 4, 0};
static const uint64_t closure_descriptor[] = {0, 4, 0};
static const uint64_t empty_ctor_descriptor[] = {300, 0};
struct Observation {
    int64_t operation, payload, distance, width, extra, kind, status;
    uint64_t heap_header, arena_header, field;
};

static void *allocate(struct Observation *o) {
    switch (o->operation) {
    case 0: return cinch_alloc_ctor(32, (int64_t)o->field);
    case 1: return cinch_alloc_ctor_8((int64_t)o->field);
    case 2: return cinch_alloc_ctor_16((int64_t)o->field);
    case 3: return cinch_alloc_ctor_24((int64_t)o->field);
    case 4: return cinch_alloc_shaped(32, o->kind, (int64_t)o->field);
    case 5: return cinch_alloc_ctor_desc(32, ctor_descriptor);
    case 6: return cinch_alloc_shaped_desc(32, o->kind, closure_descriptor);
    case 7: return cinch_alloc_ctor_desc(0, empty_ctor_descriptor);
    default: return NULL;
    }
}

/* A real newly created thread starts with the runtime's empty arena TLS.
   This is a concrete observation context, not a Source noArena assertion. */
static void *observe_thread(void *argument) {
    struct Observation *o = argument;
    cinch_reclaim_enable();
    if (getenv("CINCH_ALLOC_BAD_KIND")) { cinch_alloc_shaped(32, 8, 0); o->status=80; return NULL; }
    if (getenv("CINCH_ALLOC_BAD_ESCAPE")) { cinch_alloc_ctor(32, 255); o->status=81; return NULL; }
    if (getenv("CINCH_ALLOC_TOO_LARGE")) { cinch_alloc_ctor(INT64_MAX, 0); o->status=82; return NULL; }
    for (int arena = 0; arena != 2; ++arena) {
        int64_t handle = arena ? cinch_arena_enter_phase(4096) : 0;
        uint8_t *payload = allocate(o);
        if (!payload) { o->status=30; return NULL; }
        uint64_t header;
        memcpy(&header, payload - o->distance, (size_t)o->width);
        if (header != (arena ? o->arena_header : o->heap_header)) { o->status=31; return NULL; }
        if (o->extra) {
            uintptr_t descriptor;
            memcpy(&descriptor, payload - o->extra, sizeof(descriptor));
            if (descriptor != (uintptr_t)(o->operation == 5 ? ctor_descriptor : o->operation == 7 ? empty_ctor_descriptor : closure_descriptor)) {
                o->status=32; return NULL;
            }
        }
        /* Only the header was initialized by the allocator. Initialize every
           byte before observing payload; never claim it was born zeroed. */
        memset(payload, 0, (size_t)o->payload);
        if (payload[0] != 0 || payload[o->payload - 1] != 0) { o->status=33; return NULL; }
        if (arena) cinch_arena_exit_phase(handle);
        else cinch_free((int64_t)(uintptr_t)payload);
    }
    o->status = 0;
    return NULL;
}

int64_t observe_allocator(int64_t operation, uint64_t heap_header, uint64_t arena_header,
                          int64_t payload, int64_t distance, int64_t width, int64_t extra,
                          uint64_t field, int64_t kind) {
    if (payload <= 0 || distance != sizeof(uint64_t) || width != sizeof(uint64_t) ||
        (extra != 0 && extra != 2 * sizeof(uint64_t))) return 34;
    struct Observation o = {operation, payload, distance, width, extra, kind, 35, heap_header, arena_header, field};
    pthread_t thread;
    if (pthread_create(&thread, NULL, observe_thread, &o) != 0 || pthread_join(thread, NULL) != 0) return 36;
    if (o.status == 0) printf("Source allocator=%lld heap=%llu arena=%llu payload=%lld field=%llu: PASS\n",
        (long long)operation, (unsigned long long)heap_header, (unsigned long long)arena_header,
        (long long)payload, (unsigned long long)field);
    return o.status;
}
