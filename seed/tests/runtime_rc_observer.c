#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <limits.h>
#include <pthread.h>

extern void *cinch_alloc_ctor(int64_t, int64_t);
extern void *cinch_alloc_ctor_8(int64_t);
extern void *cinch_alloc_ctor_desc(int64_t, const uint64_t *);
extern void *cinch_alloc_shaped_desc(int64_t, int64_t, const uint64_t *);
extern int64_t cinch_bytes_new(int64_t);
extern void cinch_dup(int64_t), cinch_drop(int64_t), cinch_mark_mt(int64_t);
extern void cinch_drop_slow(int64_t), cinch_frame_release(int64_t);
extern void cinch_dup_mt(int64_t), cinch_drop_mt(int64_t), cinch_free(int64_t);
extern int64_t cinch_bytes_get(int64_t, int64_t);
extern void cinch_reclaim_enable(void);
extern int64_t cinch_arena_enter_phase(int64_t), cinch_arena_exit_phase(int64_t);
extern int64_t cinch_exit_check(int64_t);

struct Configuration {
    int64_t bits, shift, frame, released, status;
    uint64_t mask, fresh_header, frame_header, released_header;
};
static uint64_t header(const void *payload) {
    uint64_t word;
    memcpy(&word, (const uint8_t *)payload - sizeof(word), sizeof(word));
    return word;
}
static int64_t count(const struct Configuration *c, int64_t word) {
    uint64_t n = (header((const void *)(uintptr_t)word) >> c->shift) & c->mask;
    if (n & (UINT64_C(1) << (c->bits - 1))) n |= ~c->mask;
    return (int64_t)n;
}
static int64_t word(const void *payload) { return (int64_t)(uintptr_t)payload; }
static const uint64_t wide_descriptor[] = {300, 65, UINT64_C(9223372036854775809), 1};
static const uint64_t partial_closure_descriptor[] = {0, 8, 8};
/* A real C implementation of the actual native app ABI, not a Source FnDef
   or invented LLVM body. The test calls this stored pointer before release. */
static int64_t partial_closure_app(void *self, int64_t argc, const int64_t *argv) {
    int64_t *payload = self;
    return argc == 1 ? cinch_bytes_get(payload[3], 0) + argv[0] : -1;
}

/* A real fresh thread has empty arena TLS. Every observed block comes from
   the genuine linked runtime, and every counted slot is initialized before
   a release; no readable header is being promoted to an ownership witness. */
static void *observe_thread(void *argument) {
    struct Configuration *c = argument;
    if (getenv("CINCH_RC_NEGATIVE_ALLOC")) { cinch_alloc_ctor(-1, 0); c->status=60; return NULL; }
    if (getenv("CINCH_RC_IMPOSSIBLE_LAYOUT")) { cinch_alloc_ctor(INT64_MAX, 0); c->status=61; return NULL; }
    if (getenv("CINCH_RC_DYNAMIC_OOM")) { cinch_alloc_ctor(INT64_C(1073741824), 0); c->status=62; return NULL; }
    if (c->bits < 2 || c->bits > 63 || c->shift != 0 || c->mask != (UINT64_C(1) << c->bits) - 1) { c->status=10; return NULL; }
    if (getenv("CINCH_RC_SLOW_NOT_LAST")) {
        int64_t invalid = cinch_bytes_new(1); cinch_dup(invalid);
        cinch_drop_slow(invalid); c->status=63; return NULL;
    }
    if (getenv("CINCH_RC_MT_NOT_NEGATIVE")) {
        int64_t invalid = cinch_bytes_new(1);
        cinch_dup_mt(invalid); c->status=64; return NULL;
    }
    if (getenv("CINCH_RC_FREE_UNDETACHED")) {
        int64_t lost = cinch_bytes_new(1);
        int64_t *holder = cinch_alloc_ctor_8(256); holder[0] = lost;
        cinch_free(word(holder)); /* Intentionally orphan its counted child. */
        c->status=0; return NULL;
    }

    /* These direct helpers operate even before a standalone caller enables
       reclamation. Their flag must not be used to manufacture a no-op model. */
    int64_t child = cinch_bytes_new(1);
    if (count(c, child) != 1) { c->status=11; return NULL; }
    cinch_dup(child);
    if (count(c, child) != 2) { c->status=12; return NULL; }
    cinch_drop(child);
    if (count(c, child) != 1) { c->status=13; return NULL; }
    cinch_drop(0); cinch_dup(1); cinch_drop(-1);

    int64_t *parent = cinch_alloc_ctor_8(256);
    parent[0] = child; /* Move the caller's one reference into the slot. */
    if (header(parent) != c->fresh_header) { c->status=14; return NULL; }
    cinch_dup(child); /* Keep one distinct reference across the final drop. */
    cinch_dup(word(parent) | 2);
    if (count(c, word(parent)) != 2) { c->status=15; return NULL; }
    cinch_drop(word(parent) | 4);
    if (count(c, word(parent)) != 1 || count(c, child) != 2) { c->status=16; return NULL; }
    cinch_drop(word(parent));
    if (count(c, child) != 1) { c->status=17; return NULL; }
    cinch_drop(child);

    cinch_reclaim_enable();
    child = cinch_bytes_new(1);
    cinch_dup(child); cinch_dup(child); cinch_dup(child);
    int64_t *wide = cinch_alloc_ctor_desc(65 * 8, wide_descriptor);
    memset(wide, 0, 65 * 8);
    wide[0] = child; wide[63] = child; wide[64] = child;
    cinch_drop(word(wide));
    if (count(c, child) != 1) { c->status=18; return NULL; }
    cinch_drop(child);

    child = cinch_bytes_new(1);
    cinch_dup(child);
    uint64_t frame[2] = {c->frame_header, (uint64_t)child};
    if (count(c, word(frame + 1)) != c->frame) { c->status=27; return NULL; }
    cinch_drop(word(frame + 1));
    if (frame[0] != c->released_header || count(c, word(frame + 1)) != c->released || count(c, child) != 1) { c->status=19; return NULL; }
    cinch_drop(word(frame + 1)); cinch_dup(word(frame + 1));
    if (frame[0] != c->released_header || count(c, word(frame + 1)) != c->released || count(c, child) != 1) { c->status=20; return NULL; }
    cinch_drop(child);

    child = cinch_bytes_new(1);
    cinch_dup(child);
    int64_t phase = cinch_arena_enter_phase(4096);
    parent = cinch_alloc_ctor_8(256);
    parent[0] = child;
    if (count(c, word(parent)) != 0) { c->status=21; return NULL; }
    cinch_drop(word(parent));
    if (count(c, child) != 2) { c->status=22; return NULL; }
    cinch_arena_exit_phase(phase);
    if (count(c, child) != 1) { c->status=23; return NULL; }
    cinch_drop(child);

    parent = cinch_alloc_ctor_8(0); parent[0] = 0;
    cinch_mark_mt(word(parent));
    if (count(c, word(parent)) != -1) { c->status=24; return NULL; }
    cinch_dup(word(parent));
    if (count(c, word(parent)) != -2) { c->status=25; return NULL; }
    cinch_drop(word(parent));
    if (count(c, word(parent)) != -1) { c->status=26; return NULL; }
    cinch_drop(word(parent));

    child = cinch_bytes_new(1); cinch_dup(child);
    parent = cinch_alloc_ctor_8(256); parent[0] = child;
    cinch_drop_slow(word(parent));
    if (count(c, child) != 1) { c->status=28; return NULL; }
    cinch_drop(child);

    child = cinch_bytes_new(1); cinch_dup(child);
    uint64_t explicit_frame[2] = {c->frame_header, (uint64_t)child};
    cinch_frame_release(word(explicit_frame + 1));
    cinch_frame_release(word(explicit_frame + 1));
    if (explicit_frame[0] != c->released_header || count(c, child) != 1) { c->status=29; return NULL; }
    cinch_drop(child);

    parent = cinch_alloc_ctor_8(0); parent[0] = 0;
    cinch_mark_mt(word(parent)); cinch_dup_mt(word(parent));
    if (count(c, word(parent)) != -2) { c->status=30; return NULL; }
    cinch_drop_mt(word(parent));
    if (count(c, word(parent)) != -1) { c->status=31; return NULL; }
    cinch_drop_mt(word(parent));

    child = cinch_bytes_new(1);
    parent = cinch_alloc_ctor_8(256); parent[0] = child;
    int64_t transferred = parent[0]; parent[0] = 0;
    cinch_free(word(parent));
    if (count(c, transferred) != 1 || cinch_bytes_get(transferred, 0) != 0) { c->status=32; return NULL; }
    cinch_drop(transferred);

    child = cinch_bytes_new(1); cinch_dup(child);
    int64_t *closure = cinch_alloc_shaped_desc(32, 2, partial_closure_descriptor);
    closure[0] = (int64_t)(uintptr_t)&partial_closure_app;
    closure[1] = 2; closure[2] = 1; closure[3] = child;
    int64_t call_argument = 7;
    int64_t (*actual_app)(void *, int64_t, const int64_t *) = (void *)(uintptr_t)closure[0];
    if (actual_app(closure, 1, &call_argument) != 7) { c->status=33; return NULL; }
    cinch_drop(word(closure));
    if (count(c, child) != 1) { c->status=34; return NULL; }
    cinch_drop(child);
    c->status=0;
    return NULL;
}

int64_t observe_rc_protocol(int64_t bits, int64_t shift, uint64_t mask,
                           uint64_t fresh_header, uint64_t frame_header,
                           uint64_t released_header, int64_t frame, int64_t released) {
    struct Configuration c = {.bits=bits, .shift=shift, .mask=mask,
        .fresh_header=fresh_header, .frame_header=frame_header,
        .released_header=released_header, .frame=frame, .released=released, .status=99};
    pthread_t thread;
    if (pthread_create(&thread, NULL, observe_thread, &c) || pthread_join(thread, NULL)) return 98;
    if (c.status) fprintf(stderr, "native RC observation failed: %lld\n", (long long)c.status);
    else printf("rc-config %lld %lld %llu %llu %llu %llu %lld %lld\n",
        (long long)bits, (long long)shift, (unsigned long long)mask,
        (unsigned long long)fresh_header, (unsigned long long)frame_header,
        (unsigned long long)released_header, (long long)frame, (long long)released);
    return c.status;
}

#ifdef RC_OBSERVER_STANDALONE
int main(int argc, char **argv) {
    if (argc != 9) return 97;
    int64_t status = observe_rc_protocol(strtoll(argv[1], NULL, 10), strtoll(argv[2], NULL, 10),
        strtoull(argv[3], NULL, 10), strtoull(argv[4], NULL, 10), strtoull(argv[5], NULL, 10),
        strtoull(argv[6], NULL, 10), strtoll(argv[7], NULL, 10), strtoll(argv[8], NULL, 10));
    return status ? (int)status : (int)cinch_exit_check(0);
}
#endif
