// CE 5.2 header view paired with wince-sys::{window,gdi}.
#include <windows.h>
#include <sipapi.h>
#include <stddef.h>

#define CHECK(x) _Static_assert((x), #x)
#define FIELD(t, f, n) CHECK(offsetof(t, f) == n)
#define API(name, ret, ...) CHECK(__builtin_types_compatible_p(__typeof__(&name), ret (WINAPI *)(__VA_ARGS__)))
CHECK(sizeof(PAINTSTRUCT) == 64 && _Alignof(PAINTSTRUCT) == 4);
FIELD(PAINTSTRUCT, hdc, 0);
FIELD(PAINTSTRUCT, fErase, 4);
FIELD(PAINTSTRUCT, rcPaint, 8);
FIELD(PAINTSTRUCT, fRestore, 24);
FIELD(PAINTSTRUCT, fIncUpdate, 28);
FIELD(PAINTSTRUCT, rgbReserved, 32);
CHECK(sizeof(SIZE) == 8 && _Alignof(SIZE) == 4);
FIELD(SIZE, cx, 0);
FIELD(SIZE, cy, 4);
CHECK(sizeof(SIPINFO) == 48 && _Alignof(SIPINFO) == 4);
FIELD(SIPINFO, cbSize, 0);
FIELD(SIPINFO, fdwFlags, 4);
FIELD(SIPINFO, rcVisibleDesktop, 8);
FIELD(SIPINFO, rcSipRect, 24);
FIELD(SIPINFO, dwImDataSize, 40);
FIELD(SIPINFO, pvImData, 44);
CHECK(sizeof(MSG) == 28 && offsetof(MSG, pt) == 20);
CHECK(sizeof(RECT) == 16 && sizeof(POINT) == 8);
CHECK(QS_ALLINPUT == 255 && MWMO_INPUTAVAILABLE == 4 && PM_REMOVE == 1);
CHECK(ES_AUTOHSCROLL == 128 && EM_LIMITTEXT == 197 && EN_CHANGE == 768);
CHECK(EN_SETFOCUS == 256 && EN_KILLFOCUS == 512 && WS_CLIPCHILDREN == 0x02000000);
CHECK(DT_CENTER == 1 && DT_VCENTER == 4 && DT_SINGLELINE == 32 && DT_NOPREFIX == 2048);
CHECK(SIPF_ON == 1 && SIPF_LOCKED == 4 && TRANSPARENT == 1);
CHECK(WM_PAINT == 15 && WM_QUIT == 18 && WM_ERASEBKGND == 20 && WM_CAPTURECHANGED == 533);
CHECK(WM_SETTINGCHANGE == 26 && WM_DISPLAYCHANGE == 126 && WM_CANCELMODE == 31);
CHECK(WM_MOUSEMOVE == 512 && WM_LBUTTONDOWN == 513 && WM_LBUTTONUP == 514);
CHECK(WM_KEYDOWN == 256 && WM_KEYUP == 257 && WM_SETFOCUS == 7 && WM_KILLFOCUS == 8);
CHECK(VK_TAB == 9 && VK_RETURN == 13 && VK_SHIFT == 16 && VK_SPACE == 32);
CHECK(VK_LEFT == 37 && VK_UP == 38 && VK_RIGHT == 39 && VK_DOWN == 40);

API(PeekMessageW, BOOL, LPMSG, HWND, UINT, UINT, UINT);
API(MsgWaitForMultipleObjectsEx, DWORD, DWORD, const HANDLE*, DWORD, DWORD, DWORD);
API(GetCapture, HWND, void);
API(SetCapture, HWND, HWND);
API(ReleaseCapture, BOOL, void);
API(GetFocus, HWND, void);
API(GetKeyState, SHORT, int);
API(ScreenToClient, BOOL, HWND, LPPOINT);
API(GetWindowTextW, int, HWND, LPWSTR, int);
API(GetWindowTextLengthW, int, HWND);
API(SetWindowTextW, BOOL, HWND, LPCWSTR);
API(SipGetInfo, BOOL, SIPINFO*);
API(SipShowIM, BOOL, DWORD);
API(BeginPaint, HDC, HWND, LPPAINTSTRUCT);
API(EndPaint, BOOL, HWND, const PAINTSTRUCT*);
API(InvalidateRect, BOOL, HWND, LPCRECT, BOOL);
API(GetDC, HDC, HWND);
API(ReleaseDC, int, HWND, HDC);
API(SelectObject, HGDIOBJ, HDC, HGDIOBJ);
API(CreateSolidBrush, HBRUSH, COLORREF);
API(DeleteObject, BOOL, HGDIOBJ);
API(FillRect, int, HDC, LPCRECT, HBRUSH);
API(DrawTextW, int, HDC, LPCWSTR, int, LPRECT, UINT);
API(GetTextExtentExPointW, BOOL, HDC, LPCWSTR, int, int, LPINT, LPINT, LPSIZE);
API(SetTextColor, COLORREF, HDC, COLORREF);
API(SetBkMode, int, HDC, int);
API(SaveDC, int, HDC);
API(RestoreDC, BOOL, HDC, int);
API(IntersectClipRect, int, HDC, int, int, int, int);
CHECK(sizeof(LOGFONTW) == 92 && _Alignof(LOGFONTW) == 4);
FIELD(LOGFONTW, lfHeight, 0);
FIELD(LOGFONTW, lfWeight, 16);
FIELD(LOGFONTW, lfItalic, 20);
FIELD(LOGFONTW, lfCharSet, 23);
FIELD(LOGFONTW, lfFaceName, 28);
CHECK(DEFAULT_CHARSET == 1 && SPI_GETWORKAREA == 0x0030);
API(CreateFontIndirectW, HFONT, const LOGFONTW*);
API(SystemParametersInfoW, BOOL, UINT, UINT, PVOID, UINT);
