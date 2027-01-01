//! CE drawing and painting declarations.
use crate::{
    types::*,
    window::{HBRUSH, HGDIOBJ, RECT},
};
pub type HDC = HANDLE;
pub type COLORREF = DWORD;
#[repr(C)]
#[derive(Default)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub fErase: BOOL,
    pub rcPaint: RECT,
    pub fRestore: BOOL,
    pub fIncUpdate: BOOL,
    pub rgbReserved: [BYTE; 32],
}
#[repr(C)]
#[derive(Default)]
pub struct SIZE {
    pub cx: i32,
    pub cy: i32,
}
#[cfg(target_pointer_width = "32")]
const _: () = {
    use core::mem::{align_of, offset_of, size_of};
    assert!(size_of::<SIZE>() == 8 && align_of::<SIZE>() == 4);
    assert!(offset_of!(SIZE, cx) == 0 && offset_of!(SIZE, cy) == 4);
    assert!(size_of::<PAINTSTRUCT>() == 64 && align_of::<PAINTSTRUCT>() == 4);
    assert!(offset_of!(PAINTSTRUCT, hdc) == 0 && offset_of!(PAINTSTRUCT, fErase) == 4);
    assert!(offset_of!(PAINTSTRUCT, rcPaint) == 8 && offset_of!(PAINTSTRUCT, fRestore) == 24);
    assert!(
        offset_of!(PAINTSTRUCT, fIncUpdate) == 28 && offset_of!(PAINTSTRUCT, rgbReserved) == 32
    );
};
pub const DT_CENTER: UINT = 1;
pub const DT_VCENTER: UINT = 4;
pub const DT_SINGLELINE: UINT = 32;
pub const DT_NOPREFIX: UINT = 2048;
pub const TRANSPARENT: i32 = 1;
unsafe extern "system" {
    pub fn BeginPaint(hwnd: HWND, paint: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(hwnd: HWND, paint: *const PAINTSTRUCT) -> BOOL;
    pub fn InvalidateRect(hwnd: HWND, rect: *const RECT, erase: BOOL) -> BOOL;
    pub fn GetDC(hwnd: HWND) -> HDC;
    pub fn ReleaseDC(hwnd: HWND, dc: HDC) -> i32;
    pub fn SelectObject(dc: HDC, obj: HGDIOBJ) -> HGDIOBJ;
    pub fn CreateSolidBrush(color: COLORREF) -> HBRUSH;
    pub fn DeleteObject(obj: HGDIOBJ) -> BOOL;
    pub fn FillRect(dc: HDC, rect: *const RECT, brush: HBRUSH) -> i32;
    pub fn DrawTextW(dc: HDC, text: LPCWSTR, len: i32, rect: *mut RECT, flags: UINT) -> i32;
    pub fn GetTextExtentExPointW(
        dc: HDC,
        text: LPCWSTR,
        len: i32,
        width: i32,
        fit: *mut i32,
        dx: *mut i32,
        size: *mut SIZE,
    ) -> BOOL;
    pub fn SetTextColor(dc: HDC, color: COLORREF) -> COLORREF;
    pub fn SetBkMode(dc: HDC, mode: i32) -> i32;
    pub fn SaveDC(dc: HDC) -> i32;
    pub fn RestoreDC(dc: HDC, index: i32) -> BOOL;
    pub fn IntersectClipRect(dc: HDC, left: i32, top: i32, right: i32, bottom: i32) -> i32;
}

#[repr(C)]
#[derive(Default)]
pub struct LOGFONTW {
    pub lfHeight: i32,
    pub lfWidth: i32,
    pub lfEscapement: i32,
    pub lfOrientation: i32,
    pub lfWeight: i32,
    pub lfItalic: BYTE,
    pub lfUnderline: BYTE,
    pub lfStrikeOut: BYTE,
    pub lfCharSet: BYTE,
    pub lfOutPrecision: BYTE,
    pub lfClipPrecision: BYTE,
    pub lfQuality: BYTE,
    pub lfPitchAndFamily: BYTE,
    pub lfFaceName: [WCHAR; 32],
}
const _: () = {
    use core::mem::{align_of, offset_of, size_of};
    assert!(size_of::<LOGFONTW>() == 92 && align_of::<LOGFONTW>() == 4);
    assert!(offset_of!(LOGFONTW, lfHeight) == 0 && offset_of!(LOGFONTW, lfWeight) == 16);
    assert!(offset_of!(LOGFONTW, lfItalic) == 20 && offset_of!(LOGFONTW, lfCharSet) == 23);
    assert!(offset_of!(LOGFONTW, lfFaceName) == 28);
};
pub const DEFAULT_CHARSET: BYTE = 1;
unsafe extern "system" {
    pub fn CreateFontIndirectW(font: *const LOGFONTW) -> HGDIOBJ;
}

/// 40-byte CE BITMAPINFOHEADER. A 32-bit BI_RGB image needs no color table.
#[repr(C)]
pub struct BITMAPINFOHEADER {
    pub biSize: DWORD,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: WORD,
    pub biBitCount: WORD,
    pub biCompression: DWORD,
    pub biSizeImage: DWORD,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: DWORD,
    pub biClrImportant: DWORD,
}

#[repr(C)]
pub struct BITMAPINFO {
    pub bmiHeader: BITMAPINFOHEADER,
    pub bmiColors: [[BYTE; 4]; 1],
}

const _: () = {
    assert!(core::mem::size_of::<BITMAPINFOHEADER>() == 40);
    assert!(core::mem::align_of::<BITMAPINFOHEADER>() == 4);
    assert!(core::mem::offset_of!(BITMAPINFOHEADER, biBitCount) == 14);
    assert!(core::mem::offset_of!(BITMAPINFO, bmiColors) == 40);
};

pub const DIB_RGB_COLORS: UINT = 0;
pub const SRCCOPY: DWORD = 0x00cc0020;
unsafe extern "system" {
    pub fn StretchDIBits(
        dc: HDC,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src_x: i32,
        src_y: i32,
        src_w: i32,
        src_h: i32,
        bits: *const core::ffi::c_void,
        info: *const BITMAPINFO,
        usage: UINT,
        rop: DWORD,
    ) -> i32;
}
