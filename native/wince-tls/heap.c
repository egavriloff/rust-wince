#include "platform.h"

#include <stddef.h>

struct allocation {
    void *base;
    uint32_t bytes;
};

/* PSA calls and this heap are serialized by the one-thread runtime contract. */
static uint32_t live_bytes, peak_bytes;

void wince_heap_reset(void)
{
    peak_bytes = live_bytes;
}

void wince_heap_usage(uint32_t *live, uint32_t *peak)
{
    *live = live_bytes;
    *peak = peak_bytes;
}

void *wince_calloc(size_t count, size_t size)
{
    const size_t alignment = _Alignof(max_align_t);
    const size_t overhead = sizeof(struct allocation) + alignment - 1;
    if (size && count > SIZE_MAX / size)
        return NULL;
    size_t bytes = count * size;
    if (!bytes)
        bytes = 1;
    if (bytes > SIZE_MAX - overhead || bytes > UINT32_MAX - live_bytes)
        return NULL;

    void *raw = wince_heap_alloc(bytes + overhead);
    if (!raw)
        return NULL;
    uintptr_t start = (uintptr_t)raw + sizeof(struct allocation);
    uintptr_t aligned = (start + alignment - 1) & ~(uintptr_t)(alignment - 1);
    struct allocation *header = (struct allocation *)(aligned - sizeof(*header));
    header->base = raw;
    header->bytes = (uint32_t)bytes;

    live_bytes += (uint32_t)bytes;
    if (peak_bytes < live_bytes)
        peak_bytes = live_bytes;
    return (void *)aligned;
}

void wince_free(void *ptr)
{
    if (ptr) {
        struct allocation *header = (struct allocation *)ptr - 1;
        live_bytes -= header->bytes;
        wince_heap_free(header->base);
    }
}
