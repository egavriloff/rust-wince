#include "platform.h"

#include <windows.h>
#include <wincrypt.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

#include "mbedtls/platform_util.h"

typedef BOOL (WINAPI *acquire_fn)(HCRYPTPROV *, LPCWSTR, LPCWSTR, DWORD, DWORD);
typedef BOOL (WINAPI *generate_fn)(HCRYPTPROV, DWORD, BYTE *);
typedef BOOL (WINAPI *release_fn)(HCRYPTPROV, DWORD);
static generate_fn generate;
static release_fn release_provider;
static HCRYPTPROV provider;
static LONG claimed;

int wince_claim(void)
{
    return InterlockedCompareExchange(&claimed, 1, 0) == 0;
}

void wince_release(void)
{
    InterlockedExchange(&claimed, 0);
}

int wince_entropy_open(uint32_t *error)
{
    HMODULE core = GetModuleHandleW(L"coredll.dll");
    acquire_fn acquire;
    if (!core)
        goto missing;
    acquire = (acquire_fn)GetProcAddressW(core, L"CryptAcquireContextW");
    if (!acquire)
        goto missing;
    generate = (generate_fn)GetProcAddressW(core, L"CryptGenRandom");
    if (!generate)
        goto missing;
    release_provider = (release_fn)GetProcAddressW(core, L"CryptReleaseContext");
    if (!release_provider)
        goto missing;
    if (!acquire(&provider, NULL, MS_ENHANCED_PROV_W, PROV_RSA_FULL, CRYPT_VERIFYCONTEXT))
        goto missing;
    return 1;
missing:
    *error = GetLastError();
    return 0;
}

int wince_entropy_fill(uint8_t *out, size_t size, uint32_t *error)
{
    /* CE documents the initialized buffer as optional auxiliary input. */
    memset(out, 0, size);
    if (generate(provider, (DWORD)size, out))
        return 1;
    *error = GetLastError();
    return 0;
}

int wince_entropy_close(uint32_t *error)
{
    HCRYPTPROV owned = provider;
    provider = 0;
    if (release_provider(owned, 0))
        return 1;
    *error = GetLastError();
    return 0;
}

static int utc(SYSTEMTIME *now, FILETIME *checked, uint32_t *error)
{
    memset(now, 0, sizeof(*now));
    GetSystemTime(now);
    if (SystemTimeToFileTime(now, checked))
        return 1;
    *error = GetLastError();
    return 0;
}

int wince_clock_valid(uint32_t *error)
{
    SYSTEMTIME now;
    FILETIME checked;
    return utc(&now, &checked, error);
}

#define WINDOWS_EPOCH INT64_C(11644473600)
#define FILETIME_HZ UINT64_C(10000000)

int64_t wince_time(int64_t *out)
{
    FILETIME ft;
    SYSTEMTIME now;
    uint32_t error;
    int64_t seconds = INT64_MIN;
    if (utc(&now, &ft, &error)) {
        uint64_t ticks = ((uint64_t)ft.dwHighDateTime << 32) | ft.dwLowDateTime;
        seconds = (int64_t)(ticks / FILETIME_HZ) - WINDOWS_EPOCH;
    }
    if (out)
        *out = seconds;
    return seconds;
}

mbedtls_ms_time_t mbedtls_ms_time(void)
{
    FILETIME ft;
    SYSTEMTIME now;
    uint32_t error;
    if (!utc(&now, &ft, &error))
        return 0;
    uint64_t ticks = ((uint64_t)ft.dwHighDateTime << 32) | ft.dwLowDateTime;
    return (mbedtls_ms_time_t)(ticks / 10000) - WINDOWS_EPOCH * 1000;
}

struct tm *mbedtls_platform_gmtime_r(const mbedtls_time_t *time, struct tm *out)
{
    SYSTEMTIME now;
    if (*time < -WINDOWS_EPOCH || *time > (INT64_MAX / (int64_t)FILETIME_HZ) - WINDOWS_EPOCH)
        return NULL;
    uint64_t ticks = (uint64_t)(*time + WINDOWS_EPOCH) * FILETIME_HZ;
    FILETIME ft = { (DWORD)ticks, (DWORD)(ticks >> 32) };
    if (!FileTimeToSystemTime(&ft, &now))
        return NULL;
    memset(out, 0, sizeof(*out));
    out->tm_year = now.wYear - 1900;
    out->tm_mon = now.wMonth - 1;
    out->tm_mday = now.wDay;
    out->tm_hour = now.wHour;
    out->tm_min = now.wMinute;
    out->tm_sec = now.wSecond;
    out->tm_wday = now.wDayOfWeek;
    return out;
}

void *wince_heap_alloc(size_t bytes)
{
    HANDLE heap = GetProcessHeap();
    return heap ? HeapAlloc(heap, HEAP_ZERO_MEMORY, bytes) : NULL;
}

void wince_heap_free(void *ptr)
{
    HeapFree(GetProcessHeap(), 0, ptr);
}

int wince_snprintf(char *buf, size_t size, const char *format, ...)
{
    int result;
    va_list args;
    va_start(args, format);
    result = _vsnprintf(buf, size, format, args);
    va_end(args);
    if (size)
        buf[size - 1] = '\0';
    return result;
}

void mbedtls_platform_zeroize(void *ptr, size_t size)
{
    volatile unsigned char *p = ptr;
    while (size--)
        *p++ = 0;
}
