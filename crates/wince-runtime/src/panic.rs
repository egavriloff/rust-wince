use core::panic::PanicInfo;
use wince_sys::coredll::Sleep;

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {
        unsafe { Sleep(1000) }
    }
}
