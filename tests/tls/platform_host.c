/* Host-only adapter for interop and failure-injection tests. */
#define _POSIX_C_SOURCE 200809L
#include "platform.h"

#include <errno.h>
#include <fcntl.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>

static atomic_flag claimed = ATOMIC_FLAG_INIT;
static int random_fd = -1;
static int fail_open, fail_fill, fail_close, fail_clock;

void test_fail(int open, int fill, int close, int clock)
{
    fail_open = open;
    fail_fill = fill;
    fail_close = close;
    fail_clock = clock;
}

int wince_claim(void)
{
    return !atomic_flag_test_and_set(&claimed);
}

void wince_release(void)
{
    atomic_flag_clear(&claimed);
}

int wince_entropy_open(uint32_t *error)
{
    if (fail_open) {
        *error = EACCES;
        return 0;
    }
    random_fd = open("/dev/urandom", O_RDONLY | O_CLOEXEC);
    if (random_fd >= 0)
        return 1;
    *error = (uint32_t)errno;
    return 0;
}

int wince_entropy_fill(uint8_t *out, size_t size, uint32_t *error)
{
    if (fail_fill) {
        *error = EIO;
        return 0;
    }
    while (size) {
        ssize_t n = read(random_fd, out, size);
        if (n < 0 && errno == EINTR)
            continue;
        if (n <= 0) {
            *error = n < 0 ? (uint32_t)errno : EIO;
            return 0;
        }
        size -= (size_t)n;
        out += n;
    }
    return 1;
}

int wince_entropy_close(uint32_t *error)
{
    int rc = close(random_fd);
    random_fd = -1;
    if (rc == 0 && !fail_close)
        return 1;
    *error = rc ? (uint32_t)errno : EIO;
    return 0;
}

int wince_clock_valid(uint32_t *error)
{
    if (!fail_clock && time(NULL) != (time_t)-1)
        return 1;
    *error = EIO;
    return 0;
}


void *wince_heap_alloc(size_t bytes)
{
    return calloc(1, bytes);
}

void wince_heap_free(void *ptr)
{
    free(ptr);
}
