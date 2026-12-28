//! Keys for a window that never gets the focus. While it is open, what is typed goes to it and not to the program in
//! front. So no menu closes, no game notices, and there is no focus to give back.

use std::{cell::RefCell, collections::HashSet, io, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_BROWSER_BACK, VK_CONTROL, VK_LAUNCH_APP2, VK_LCONTROL, VK_LMENU,
            VK_LSHIFT, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_SHIFT,
        },
        WindowsAndMessaging::{
            CallNextHookEx, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HC_ACTION,
            HHOOK, KBDLLHOOKSTRUCT, LLKHF_UP, WH_KEYBOARD_LL, WM_APP,
        },
    },
};

/// Sent to the thread that listens: the key, and whether it went down.
pub const WM_KEY: u32 = WM_APP + 1;

thread_local! {
    /// Keys whose press the program in front never saw. It must not see their release either.
    static TAKEN: RefCell<HashSet<u32>> = RefCell::default();
}

pub struct Keys(HHOOK);

impl Keys {
    /// For this thread, which has to look for messages.
    pub fn listen() -> io::Result<Self> {
        TAKEN.with_borrow_mut(HashSet::clear);
        let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(heard), null_mut(), 0) };
        if hook.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(hook))
        }
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        unsafe { UnhookWindowsHookEx(self.0) };
    }
}

pub fn is_down(key: u16) -> bool {
    unsafe { GetAsyncKeyState(key.into()) < 0 }
}

/// Volume and media keys do what they always do.
fn is_ours(key: u32) -> bool {
    !(u32::from(VK_BROWSER_BACK)..=u32::from(VK_LAUNCH_APP2)).contains(&key)
}

/// Left and right are the same to us.
fn plain(key: u32) -> u16 {
    match key as u16 {
        VK_LSHIFT | VK_RSHIFT => VK_SHIFT,
        VK_LCONTROL | VK_RCONTROL => VK_CONTROL,
        VK_LMENU | VK_RMENU => VK_MENU,
        key => key,
    }
}

/// Windows calls this on the thread that listens, and waits for it with every key.
unsafe extern "system" fn heard(code: i32, what: WPARAM, about: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let key = &*(about as *const KBDLLHOOKSTRUCT);
        if is_ours(key.vkCode) {
            let down = key.flags & LLKHF_UP == 0;
            PostThreadMessageW(
                GetCurrentThreadId(),
                WM_KEY,
                plain(key.vkCode).into(),
                down.into(),
            );
            let take = TAKEN.with_borrow_mut(|taken| {
                if !down {
                    // Keys of the shortcut are still down, and the program in front waits for their release.
                    return taken.remove(&key.vkCode);
                }
                if !is_down(key.vkCode as u16) {
                    taken.insert(key.vkCode);
                }
                true
            });
            if take {
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, what, about)
}
