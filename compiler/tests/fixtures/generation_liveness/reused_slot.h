/* One static cell behind the emitted program's allocation hooks. Every
 * generation of the program is placed at this one address, and AddressSanitizer
 * is told when the cell is dead, so a use between two lifetimes is reported
 * while a use of the reused address is not. */
#include <stddef.h>
#include <stdint.h>
#include <stdio.h> /* llp64-scan: allow, native harness */
#include <stdlib.h> /* llp64-scan: allow, native harness */
#if defined(__has_feature)
#if __has_feature(address_sanitizer)
#include <sanitizer/asan_interface.h> /* llp64-scan: allow, native harness */
#define REUSE_POISON(cell, size) __asan_poison_memory_region((cell), (size))
#define REUSE_UNPOISON(cell, size) __asan_unpoison_memory_region((cell), (size))
#endif
#endif
#ifndef REUSE_POISON
#define REUSE_POISON(cell, size) ((void)(cell))
#define REUSE_UNPOISON(cell, size) ((void)(cell))
#endif
static union { max_align_t align; unsigned char bytes[64]; } reuse_cell;
static int reuse_live;
static unsigned reuse_placed;
static void *reuse_allocate(size_t size) {
    if (reuse_live || size > sizeof reuse_cell) abort();
    reuse_live = 1;
    REUSE_UNPOISON(&reuse_cell, sizeof reuse_cell);
    fprintf(stderr, "PLACE %u %p\n", ++reuse_placed, (void *)&reuse_cell);
    return &reuse_cell;
}
static void reuse_release(void *cell, uint64_t generation) {
    if (!reuse_live || cell != (void *)&reuse_cell) abort();
    fprintf(stderr, "RELEASE %llu %p\n", (unsigned long long)generation, cell);
    reuse_live = 0;
    REUSE_POISON(&reuse_cell, sizeof reuse_cell);
}
#define QCORE_BUFFER_MALLOC reuse_allocate
#define QCORE_BUFFER_FREE(buffer) reuse_release((buffer), (buffer)->generation)
