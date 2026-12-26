// Linked only into a profiling build. The generated IR owns the counters.
// Write process-wide totals once after cinch_run_main has returned.
#include <fcntl.h>
#include <inttypes.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>

extern _Atomic uint64_t __cinch_profile_counts[];
void __cinch_profile_finish(void) {
    const char *path = getenv("CINCH_PROFILE_SITES");
    if (!path || !*path) return;
    int fd = open(path, O_WRONLY | O_CREAT | O_EXCL, 0600);
    if (fd < 0) {
        perror("cinch ownership profile");
        return;
    }
    FILE *out = fdopen(fd, "w");
    if (!out) {
        close(fd);
        return;
    }
    fputs("{\"sites\":" SITE_LABELS ",\"counts\":[", out);
    for (size_t i = 0; i < 2 * SITE_COUNT; ++i) {
        uint64_t n = atomic_load_explicit(&__cinch_profile_counts[i], memory_order_relaxed);
        fprintf(out, "%s%" PRIu64, i ? "," : "", n);
    }
    fputs("]}\n", out);
    if (fclose(out)) perror("cinch ownership profile");
}
