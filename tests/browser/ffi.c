#include <stddef.h>
#include <windows.h>

_Static_assert(sizeof(BITMAPINFOHEADER) == 40, "BITMAPINFOHEADER size");
_Static_assert(_Alignof(BITMAPINFOHEADER) == 4, "BITMAPINFOHEADER alignment");
_Static_assert(offsetof(BITMAPINFOHEADER, biBitCount) == 14, "bit count offset");
_Static_assert(offsetof(BITMAPINFO, bmiColors) == 40, "color table offset");
_Static_assert(sizeof(MEMORYSTATUS) == 32, "MEMORYSTATUS size");
_Static_assert(offsetof(MEMORYSTATUS, dwAvailVirtual) == 28, "virtual memory offset");
_Static_assert(ES_PASSWORD == 0x20, "password EDIT style");

int (WINAPI *const ce_blit)(HDC,int,int,int,int,int,int,int,int,const void *,
    const BITMAPINFO *,UINT,DWORD) = StretchDIBits;
void (WINAPI *const ce_memory)(LPMEMORYSTATUS) = GlobalMemoryStatus;
