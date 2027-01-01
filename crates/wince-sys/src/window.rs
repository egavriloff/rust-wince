use crate::types::*;

pub type HINSTANCE = HANDLE;
pub type HICON = HANDLE;
pub type HCURSOR = HANDLE;
pub type HBRUSH = HANDLE;
pub type HMENU = HANDLE;
pub type HGDIOBJ = HANDLE;
pub type ATOM = WORD;

pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;

pub type WNDPROC = Option<unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT>;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: UINT,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: DWORD,
    pub pt: POINT,
}

#[repr(C)]
pub struct WNDCLASSW {
    pub style: UINT,
    pub lpfnWndProc: WNDPROC,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HCURSOR,
    pub hbrBackground: HBRUSH,
    pub lpszMenuName: LPCWSTR,
    pub lpszClassName: LPCWSTR,
}

#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(core::mem::size_of::<POINT>() == 8);
    assert!(core::mem::size_of::<RECT>() == 16);
    assert!(core::mem::size_of::<MSG>() == 28);
    assert!(core::mem::size_of::<WNDCLASSW>() == 40);
    assert!(core::mem::align_of::<WNDCLASSW>() == 4);
    assert!(core::mem::offset_of!(WNDCLASSW, lpfnWndProc) == 4);
    assert!(core::mem::offset_of!(WNDCLASSW, lpszClassName) == 36);
};

pub const WS_BORDER: DWORD = 0x00800000;
pub const WS_CAPTION: DWORD = 0x00c00000;
pub const WS_CHILD: DWORD = 0x40000000;
pub const WS_POPUP: DWORD = 0x80000000;
pub const WS_SYSMENU: DWORD = 0x00080000;
pub const WS_TABSTOP: DWORD = 0x00010000;
pub const WS_VISIBLE: DWORD = 0x10000000;
pub const WS_VSCROLL: DWORD = 0x00200000;

pub const BS_PUSHBUTTON: DWORD = 0;

pub const ES_PASSWORD: DWORD = 0x20;
pub const ES_MULTILINE: DWORD = 4;
pub const ES_AUTOVSCROLL: DWORD = 64;
pub const ES_READONLY: DWORD = 0x800;

pub const WM_CREATE: UINT = 1;
pub const WM_DESTROY: UINT = 2;
pub const WM_SIZE: UINT = 5;
pub const WM_CLOSE: UINT = 16;
pub const WM_SETFONT: UINT = 48;
pub const WM_COMMAND: UINT = 273;

pub const SW_SHOW: i32 = 5;
pub const IDOK: usize = 1;

pub const SM_CXSCREEN: i32 = 0;
pub const SM_CYSCREEN: i32 = 1;

pub const CW_USEDEFAULT: i32 = i32::MIN;

unsafe extern "system" {
    pub fn RegisterClassW(lpWndClass: *const WNDCLASSW) -> ATOM;

    pub fn CreateWindowExW(
        dwExStyle: DWORD,
        lpClassName: LPCWSTR,
        lpWindowName: LPCWSTR,
        dwStyle: DWORD,
        x: i32,
        y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: HMENU,
        hInstance: HINSTANCE,
        lpParam: LPVOID,
    ) -> HWND;

    pub fn DefWindowProcW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;

    pub fn DestroyWindow(hWnd: HWND) -> BOOL;

    pub fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;

    pub fn UpdateWindow(hWnd: HWND) -> BOOL;

    pub fn GetMessageW(
        lpMsg: *mut MSG,
        hWnd: HWND,
        wMsgFilterMin: UINT,
        wMsgFilterMax: UINT,
    ) -> BOOL;

    pub fn TranslateMessage(lpMsg: *const MSG) -> BOOL;

    pub fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;

    pub fn PostQuitMessage(nExitCode: i32);

    pub fn GetModuleHandleW(lpModuleName: LPCWSTR) -> HINSTANCE;

    pub fn GetClientRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;

    pub fn GetSystemMetrics(nIndex: i32) -> i32;

    pub fn MoveWindow(
        hWnd: HWND,
        x: i32,
        y: i32,
        nWidth: i32,
        nHeight: i32,
        bRepaint: BOOL,
    ) -> BOOL;

    pub fn SendMessageW(hWnd: HWND, Msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;

    pub fn GetStockObject(i: i32) -> HGDIOBJ;

    pub fn SetFocus(hWnd: HWND) -> HWND;

    pub fn IsDialogMessageW(hDlg: HWND, lpMsg: *mut MSG) -> BOOL;
}

pub const DEFAULT_GUI_FONT: i32 = 17;
pub const SYSTEM_FONT: i32 = 13;

pub const ERROR_CLASS_ALREADY_EXISTS: DWORD = 1410;

unsafe extern "system" {
    pub fn UnregisterClassW(lpClassName: LPCWSTR, hInstance: HINSTANCE) -> BOOL;

    pub fn GetDlgItem(hDlg: HWND, nIDDlgItem: i32) -> HWND;

    pub fn GetSysColorBrush(nIndex: i32) -> HBRUSH;

    pub fn IsWindow(hWnd: HWND) -> BOOL;

    pub fn SystemParametersInfoW(
        uiAction: UINT,
        uiParam: UINT,
        pvParam: LPVOID,
        fWinIni: UINT,
    ) -> BOOL;
}

pub const SYSTEM_COLOR_BASE_OFFSET: i32 = 0x40000000;
pub const COLOR_WINDOW: i32 = SYSTEM_COLOR_BASE_OFFSET + 5;
pub const COLOR_BTNFACE: i32 = SYSTEM_COLOR_BASE_OFFSET + 15;

pub const WS_CLIPCHILDREN: DWORD = 0x02000000;
pub const WM_ACTIVATE: UINT = 6;
pub const WM_SETFOCUS: UINT = 7;
pub const WM_KILLFOCUS: UINT = 8;
pub const WM_PAINT: UINT = 15;
pub const WM_QUIT: UINT = 18;
pub const WM_ERASEBKGND: UINT = 20;
pub const WM_SETTINGCHANGE: UINT = 26;
pub const WM_CANCELMODE: UINT = 31;
pub const WM_DISPLAYCHANGE: UINT = 126;
pub const WM_KEYDOWN: UINT = 256;
pub const WM_KEYUP: UINT = 257;
pub const WM_MOUSEMOVE: UINT = 512;
pub const WM_LBUTTONDOWN: UINT = 513;
pub const WM_LBUTTONUP: UINT = 514;
pub const WM_CAPTURECHANGED: UINT = 533;
pub const VK_TAB: usize = 9;
pub const VK_RETURN: usize = 13;
pub const VK_SHIFT: i32 = 16;
pub const VK_SPACE: usize = 32;
pub const VK_LEFT: usize = 37;
pub const VK_UP: usize = 38;
pub const VK_RIGHT: usize = 39;
pub const VK_DOWN: usize = 40;
pub const ES_AUTOHSCROLL: DWORD = 128;
pub const EM_LIMITTEXT: UINT = 197;
pub const EN_SETFOCUS: usize = 256;
pub const EN_KILLFOCUS: usize = 512;
pub const EN_CHANGE: usize = 768;
pub const PM_REMOVE: UINT = 1;
pub const QS_ALLINPUT: DWORD = 255;
pub const MWMO_INPUTAVAILABLE: DWORD = 4;
pub const SW_HIDE: i32 = 0;

unsafe extern "system" {
    pub fn PeekMessageW(msg: *mut MSG, hwnd: HWND, min: UINT, max: UINT, remove: UINT) -> BOOL;
    pub fn MsgWaitForMultipleObjectsEx(
        count: DWORD,
        handles: *const HANDLE,
        timeout: DWORD,
        mask: DWORD,
        flags: DWORD,
    ) -> DWORD;
    pub fn GetCapture() -> HWND;
    pub fn SetCapture(hwnd: HWND) -> HWND;
    pub fn ReleaseCapture() -> BOOL;
    pub fn GetFocus() -> HWND;
    pub fn GetKeyState(key: i32) -> i16;
    pub fn ScreenToClient(hwnd: HWND, point: *mut POINT) -> BOOL;
    pub fn GetWindowTextW(hwnd: HWND, buffer: LPWSTR, capacity: i32) -> i32;
    pub fn GetWindowTextLengthW(hwnd: HWND) -> i32;
    pub fn SetWindowTextW(hwnd: HWND, text: LPCWSTR) -> BOOL;
}

#[repr(C)]
#[derive(Default)]
pub struct SIPINFO {
    pub cbSize: DWORD,
    pub fdwFlags: DWORD,
    pub rcVisibleDesktop: RECT,
    pub rcSipRect: RECT,
    pub dwImDataSize: DWORD,
    pub pvImData: LPVOID,
}
pub type SipGetInfo = unsafe extern "system" fn(*mut SIPINFO) -> BOOL;
pub type SipShowIM = unsafe extern "system" fn(DWORD) -> BOOL;
pub const SIPF_ON: DWORD = 1;
pub const SIPF_LOCKED: DWORD = 4;

#[cfg(target_pointer_width = "32")]
const _: () = {
    use core::mem::{align_of, offset_of, size_of};
    assert!(size_of::<SIPINFO>() == 48 && align_of::<SIPINFO>() == 4);
    assert!(offset_of!(SIPINFO, cbSize) == 0 && offset_of!(SIPINFO, fdwFlags) == 4);
    assert!(offset_of!(SIPINFO, rcVisibleDesktop) == 8 && offset_of!(SIPINFO, rcSipRect) == 24);
    assert!(offset_of!(SIPINFO, dwImDataSize) == 40 && offset_of!(SIPINFO, pvImData) == 44);
};

pub const SPI_GETWORKAREA: UINT = 0x0030;
