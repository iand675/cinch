// Isolate loop cost from process startup, unwinding at exit and writing files.
// Build twice, linking the same driver against the reference and candidate archives.
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

extern int64_t cinch_run_main(int64_t (*entry)(void));
extern int64_t cinch_alloc_ctor_8(int64_t);
extern void cinch_free(int64_t);

static int allocate;
static int iterations;
static uint64_t elapsed;

static uint64_t now(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) abort();
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static int64_t work(void) {
    uint64_t x = 42;
    uint64_t start = now();
    for (int i = 0; i < iterations; ++i) {
        if (allocate) {
            int64_t p = cinch_alloc_ctor_8(0);
            *(uint64_t *)(uintptr_t)p = x;
            cinch_free(p);
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
    }
    elapsed = now() - start;
    return (int64_t)x;
}

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    allocate = atoi(argv[1]);
    iterations = atoi(argv[2]);
    int64_t checksum = cinch_run_main(work);
    printf("%" PRIu64 " %" PRId64 "\n", elapsed, checksum);
    return 0;
}
