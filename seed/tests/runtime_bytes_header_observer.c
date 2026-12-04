#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern int64_t cinch_bytes_new(int64_t);
extern int64_t cinch_bytes_from_data(int64_t, int64_t);
extern int64_t cinch_map_package_bytes(int64_t, int64_t);
extern int64_t cinch_bytes_len(int64_t);
extern int64_t cinch_bytes_get(int64_t, int64_t);
extern int64_t cinch_bytes_set(int64_t, int64_t, int64_t);
extern void cinch_reclaim_enable(void);
extern void cinch_dup(int64_t);
extern void cinch_drop(int64_t);

static uint64_t observed_header(int64_t word, size_t distance, size_t width) {
    uint64_t header;
    memcpy(&header, (const uint8_t *)(uintptr_t)word - distance, width);
    return header;
}

/* The public Source API supplies all four metadata values. This observer uses
   only actual successful runtime producers, never a descriptor-made pointer. */
int64_t observe_bytes_header(int64_t operation, uint64_t expected_header,
                             int64_t distance, int64_t width, int64_t fresh_rc) {
    if (distance != sizeof(uint64_t) || width != sizeof(uint64_t) || fresh_rc <= 0)
        return 20;
    cinch_reclaim_enable();
    int64_t word;
    FILE *file = NULL;
    if (operation == 0) {
        word = cinch_bytes_new(3);
        if (cinch_bytes_len(word) != 3 || cinch_bytes_get(word, 0) != 0 || cinch_bytes_get(word, 2) != 0)
            return 21;
        cinch_bytes_set(word, 1, 73);
        if (cinch_bytes_get(word, 1) != 73) return 22;
    } else if (operation == 1) {
        uint8_t original[2] = {17, 29};
        word = cinch_bytes_from_data((int64_t)(uintptr_t)original, 2);
        original[0] = 99;
        if (cinch_bytes_len(word) != 2 || cinch_bytes_get(word, 0) != 17)
            return 23;
    } else if (operation == 2) {
        file = tmpfile();
        if (!file || fwrite("Z", 1, 1, file) != 1 || fflush(file) != 0) return 24;
        word = cinch_map_package_bytes(fileno(file), 1);
        if (word <= 0 || cinch_bytes_len(word) != 1 || cinch_bytes_get(word, 0) != 90)
            return 25;
    } else {
        return 26;
    }
    uint64_t before = observed_header(word, (size_t)distance, (size_t)width);
    if (before != expected_header) return 27;
    cinch_dup(word);
    uint64_t after = observed_header(word, (size_t)distance, (size_t)width);
    if (after - before != (uint64_t)fresh_rc) return 28;
    cinch_drop(word);
    if (observed_header(word, (size_t)distance, (size_t)width) != before) return 29;
    if (operation == 2 && getenv("CINCH_HEADER_WRITE_READONLY")) {
        cinch_bytes_set(word, 0, 1);
        return 30;
    }
    cinch_drop(word);
    if (file) fclose(file);
    printf("source-getters producer=%lld header=%llu distance=%lld width=%lld fresh_rc=%lld: PASS\n",
           (long long)operation, (unsigned long long)expected_header,
           (long long)distance, (long long)width, (long long)fresh_rc);
    return 0;
}
