//! Sees the user's own keys, on a thread that does nothing else: Windows
//! drops a watcher that is slow. Only "a key of the shortcut" or "another
//! key" is passed on, never which one.

use std::{
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicIsize, Ordering},
        mpsc::sync_channel,
    },
    thread,
};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL, VK_LWIN, VK_MENU, VK_RCONTROL,
            VK_RWIN, VK_SHIFT,
        },
        WindowsAndMessaging::{
            CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
            PostMessageW, SetWindowsHookExW, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
        },
    },
};

static WINDOW: AtomicIsize = AtomicIsize::new(0);

unsafe extern "system" fn key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: Windows gives this for this kind of watcher.
        let key = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        if key.flags & LLKHF_INJECTED == 0 {
            let ours = [VK_LCONTROL, VK_RCONTROL, VK_LWIN, VK_RWIN]
                .iter()
                .any(|one| u32::from(*one) == key.vkCode);
            let what = if ours {
                Some(super::KEYS)
            } else if matches!(w as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
                Some(super::OTHER)
            } else {
                None
            };
            if let Some(what) = what {
                let window = WINDOW.load(Ordering::Relaxed) as HWND;
                // SAFETY: it only leaves a message at our own window.
                unsafe { PostMessageW(window, what, 0, 0) };
            }
        }
    }
    // SAFETY: the values Windows gave: every key goes on to its app.
    unsafe { CallNextHookEx(null_mut(), code, w, l) }
}

pub fn watch(window: HWND) -> bool {
    WINDOW.store(window as isize, Ordering::Relaxed);
    let (tell, told) = sync_channel(1);
    thread::spawn(move || {
        // SAFETY: the function lives as long as the program; the message is
        // owned.
        unsafe {
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), GetModuleHandleW(null()), 0);
            let _ = tell.send(!hook.is_null());
            let mut message: MSG = std::mem::zeroed();
            while !hook.is_null() && GetMessageW(&mut message, null_mut(), 0, 0) > 0 {}
        }
    });
    told.recv().unwrap_or(false)
}

pub fn down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: a plain question.
    unsafe { GetAsyncKeyState(key.into()) < 0 }
}

/// Whether the keys of the shortcut are down, and no other such key.
pub fn shortcut_down(name: &str) -> bool {
    let win = down(VK_LWIN) || down(VK_RWIN);
    if down(VK_SHIFT) || down(VK_MENU) {
        return false;
    }
    match name {
        "right-ctrl" => down(VK_RCONTROL) && !down(VK_LCONTROL) && !win,
        _ => down(VK_CONTROL) && win,
    }
}

/// Whether any key is held that would make shortcuts of written letters.
pub fn any_held() -> bool {
    [VK_CONTROL, VK_LWIN, VK_RWIN, VK_MENU, VK_SHIFT]
        .into_iter()
        .any(down)
}
