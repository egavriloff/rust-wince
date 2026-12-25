use crate::types::*;
use crate::window::HINSTANCE;

unsafe extern "system" {
    pub fn GetModuleFileNameW(hModule: HINSTANCE, lpFilename: LPWSTR, nSize: DWORD) -> DWORD;

    pub fn GetCommandLineW() -> LPWSTR;

    pub fn GetTempPathW(nBufferLength: DWORD, lpBuffer: LPWSTR) -> DWORD;
}
