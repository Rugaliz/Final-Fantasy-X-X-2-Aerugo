//! What the program says when it was not started from a terminal. (Windows opens a console of its own beside a program that
//! asks for one, so the game does not; it writes into the one it was started from.)

/// Takes the terminal the program was started from. False: there is none, and nobody sees what is written.
#[cfg(windows)]
pub fn attach() -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    let seen = || !std::io::stderr().as_raw_handle().is_null();
    if !seen() {
        // SAFETY: no pointers; it fails when the parent has no console.
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    seen()
}

#[cfg(not(windows))]
pub fn attach() -> bool {
    true
}

/// A message in a window of its own, for when nobody sees the terminal.
pub fn show_error(title: &str, text: &str) {
    use sdl3::messagebox::{MessageBoxFlag, show_simple_message_box};
    if let Err(e) = show_simple_message_box(MessageBoxFlag::ERROR, title, text, None) {
        log::error!("no message window: {e}");
    }
}
