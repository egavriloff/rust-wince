// Match the CE 5.2 header view used by the SDK. No claim about ROM code.
#include <windows.h>
#include <stddef.h>

#define CHECK(expr) _Static_assert((expr), #expr)
#define SAME(a,b) CHECK(__builtin_types_compatible_p(a,b))
CHECK(sizeof(void *) == 4 && sizeof(WCHAR) == 2);
CHECK(sizeof(LRESULT) == 4 && (LRESULT)-1 < 0);
CHECK(sizeof(WPARAM) == 4 && (WPARAM)-1 > 0);
CHECK(sizeof(LPARAM) == 4 && (LPARAM)-1 < 0);
SAME(WNDPROC, LRESULT (CALLBACK *)(HWND, UINT, WPARAM, LPARAM));
SAME(LPTHREAD_START_ROUTINE, DWORD (WINAPI *)(LPVOID));
SAME(LPTOP_LEVEL_EXCEPTION_FILTER, LONG (WINAPI *)(struct _EXCEPTION_POINTERS *));
SAME(__typeof__(&SendMessageW), LRESULT (WINAPI *)(HWND, UINT, WPARAM, LPARAM));
SAME(__typeof__(&GetExitCodeThread), BOOL (WINAPI *)(HANDLE, LPDWORD));
SAME(__typeof__(&InterlockedExchange), LONG (WINAPI *)(volatile LONG *, LONG));
SAME(__typeof__(&InterlockedCompareExchange), LONG (WINAPI *)(volatile LONG *, LONG, LONG));
CHECK(sizeof(WNDCLASSW) == 40 && _Alignof(WNDCLASSW) == 4);
CHECK(offsetof(WNDCLASSW, lpfnWndProc) == 4);
CHECK(offsetof(WNDCLASSW, lpszClassName) == 36);
CHECK(sizeof(EXCEPTION_POINTERS) == 8 && _Alignof(EXCEPTION_POINTERS) == 4);
CHECK(offsetof(EXCEPTION_POINTERS, ExceptionRecord) == 0);
CHECK(offsetof(EXCEPTION_POINTERS, ContextRecord) == 4);
CHECK(offsetof(EXCEPTION_RECORD, ExceptionCode) == 0);
