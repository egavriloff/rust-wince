use crate::ffi::{WideCStr, WideCString};
use core::mem::MaybeUninit;
use core::ptr;

use wince_sys::types::*;
use wince_sys::window::*;

use crate::io::{Error, ErrorKind, Result};

const CLASS_NAME: &str = "RustWinceTextDialog";

fn wide(text: &str) -> Result<WideCString> {
    WideCString::new(text).ok_or_else(|| ErrorKind::InvalidInput.into())
}

#[cfg(target_arch = "arm")]
#[unsafe(naked)]
unsafe extern "system" fn window_proc(_: HWND, _: UINT, _: WPARAM, _: LPARAM) -> LRESULT {
    wince_runtime::arm_callback!(window_proc_body)
}

#[cfg(not(target_arch = "arm"))]
use window_proc_body as window_proc;

unsafe extern "system" fn window_proc_body(
    hwnd: HWND,
    message: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_COMMAND if wparam & 0xffff == IDOK => {
                DestroyWindow(hwnd);
                0
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

pub fn text_dialog(title: &str, text: &str) -> Result<()> {
    let class_name = wide(CLASS_NAME)?;
    let title = wide(title)?;
    let text = wide(&text.replace("\r\n", "\n").replace('\n', "\r\n"))?;
    let edit_class = wide("EDIT")?;
    let button_class = wide("BUTTON")?;
    let button_text = wide("OK")?;

    unsafe {
        let instance = GetModuleHandleW(ptr::null());

        let class = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(window_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: ptr::null_mut(),
            hCursor: ptr::null_mut(),
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            lpszMenuName: ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };

        if RegisterClassW(&class) == 0 {
            return Err(Error::last_os_error());
        }

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_CAPTION | WS_SYSMENU,
            0,
            0,
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN) * 4 / 5,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null_mut(),
        );

        if hwnd.is_null() {
            let error = Error::last_os_error();
            UnregisterClassW(class_name.as_ptr(), instance);
            return Err(error);
        }

        let result = run_dialog(
            hwnd,
            instance,
            &edit_class,
            &button_class,
            &button_text,
            &text,
        );

        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }

        UnregisterClassW(class_name.as_ptr(), instance);

        result
    }
}

unsafe fn run_dialog(
    hwnd: HWND,
    instance: HINSTANCE,
    edit_class: &WideCStr,
    button_class: &WideCStr,
    button_text: &WideCStr,
    text: &WideCStr,
) -> Result<()> {
    unsafe {
        let mut rect = MaybeUninit::<RECT>::zeroed();

        if GetClientRect(hwnd, rect.as_mut_ptr()) == 0 {
            return Err(Error::last_os_error());
        }

        let rect = rect.assume_init();
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;

        let margin = 8;
        let button_height = height / 10;
        let button_width = width / 3;

        let edit = CreateWindowExW(
            0,
            edit_class.as_ptr(),
            text.as_ptr(),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_VSCROLL
                | ES_MULTILINE
                | ES_AUTOVSCROLL
                | ES_READONLY,
            margin,
            margin,
            width - margin * 2,
            height - button_height - margin * 3,
            hwnd,
            2usize as HMENU,
            instance,
            ptr::null_mut(),
        );

        if edit.is_null() {
            return Err(Error::last_os_error());
        }

        let button = CreateWindowExW(
            0,
            button_class.as_ptr(),
            button_text.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
            (width - button_width) / 2,
            height - button_height - margin,
            button_width,
            button_height,
            hwnd,
            IDOK as HMENU,
            instance,
            ptr::null_mut(),
        );

        if button.is_null() {
            return Err(Error::last_os_error());
        }

        let font = GetStockObject(DEFAULT_GUI_FONT);

        if !font.is_null() {
            SendMessageW(edit, WM_SETFONT, font as WPARAM, 1);
            SendMessageW(button, WM_SETFONT, font as WPARAM, 1);
        }

        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        SetFocus(edit);

        let mut message = MaybeUninit::<MSG>::zeroed();

        while IsWindow(hwnd) != 0 {
            let status = GetMessageW(message.as_mut_ptr(), ptr::null_mut(), 0, 0);

            if status == -1 {
                return Err(Error::last_os_error());
            }

            if status == 0 {
                PostQuitMessage((*message.as_ptr()).wParam as i32);
                break;
            }

            TranslateMessage(message.as_ptr());
            DispatchMessageW(message.as_ptr());
        }

        Ok(())
    }
}
