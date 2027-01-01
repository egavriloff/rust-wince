#ifndef WINCE_TLS_PLATFORM_H
#define WINCE_TLS_PLATFORM_H
#include <stddef.h>
#include <stdint.h>

int wince_claim(void);
void wince_release(void);
int wince_entropy_open(uint32_t *error);
int wince_entropy_fill(uint8_t *out, size_t size, uint32_t *error);
int wince_entropy_close(uint32_t *error);
int wince_clock_valid(uint32_t *error);
int64_t wince_time(int64_t *out);
/* The native allocator returns a zero-filled block. The shared adapter
 * provides C alignment before exposing it to Mbed TLS. */
void *wince_heap_alloc(size_t bytes);
void wince_heap_free(void *ptr);
void wince_heap_reset(void);
void wince_heap_usage(uint32_t *live, uint32_t *peak);
void *wince_calloc(size_t count, size_t size);
void wince_free(void *ptr);
int wince_snprintf(char *buf, size_t size, const char *format, ...);

#endif
