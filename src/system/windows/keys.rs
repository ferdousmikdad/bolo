//! Sees the user's own keys, on a thread that does nothing else: Windows
//! drops a watcher that is slow. Only "a key of the shortcut" or "another
//! key" is passed on, never which one.

use std::{
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering},
        mpsc::sync_channel,
    },
    thread,
};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, VIRTUAL_KEY, VK_LCONTROL, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RWIN,
            VK_SHIFT,
        },
        WindowsAndMessaging::{
            CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
            PostMessageW, SetWindowsHookExW, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
        },
    },
};

static WINDOW: AtomicIsize = AtomicIsize::new(0);

/// The keys a shortcut may have.
const OURS: [VIRTUAL_KEY; 4] = [VK_LCONTROL, VK_RCONTROL, VK_LWIN, VK_RWIN];
/// Which of them the hand holds, one bit each.
static HAND: AtomicU8 = AtomicU8::new(0);
/// Windows was told that they are let go, while the hand still holds them.
static LIFTED: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: Windows gives this for this kind of watcher.
        let key = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        if key.flags & LLKHF_INJECTED == 0 {
            let goes_down = matches!(w as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let ours = OURS.iter().position(|one| u32::from(*one) == key.vkCode);
            let what = if let Some(place) = ours {
                let bit = 1 << place;
                if goes_down {
                    let before = HAND.fetch_or(bit, Ordering::Relaxed);
                    if before & bit != 0 && LIFTED.load(Ordering::Relaxed) {
                        // A held key says so again and again: that would
                        // press it anew.
                        return 1;
                    }
                } else {
                    HAND.fetch_and(!bit, Ordering::Relaxed);
                }
                Some(super::KEYS)
            } else if goes_down {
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

/// Which of our keys the hand holds. Until they are lifted Windows is asked,
/// as a letting go can be missed while the screen is locked.
fn holds() -> [bool; 4] {
    if LIFTED.load(Ordering::Relaxed) {
        let hand = HAND.load(Ordering::Relaxed);
        [0, 1, 2, 3].map(|place| hand & (1 << place) != 0)
    } else {
        OURS.map(down)
    }
}

/// From now on what is written is not made into shortcuts, though the hand
/// still holds the keys. It ends when they are all let go.
pub fn lift() {
    let held: Vec<_> = OURS.into_iter().filter(|key| down(*key)).collect();
    let bits = OURS
        .iter()
        .enumerate()
        .filter(|(_, key)| held.contains(key))
        .fold(0, |all, (place, _)| all | 1 << place);
    HAND.store(bits, Ordering::Relaxed);
    LIFTED.store(true, Ordering::Relaxed);
    super::write::let_go(&held);
}

/// Whether the keys of the shortcut are down, and no other such key.
pub fn shortcut_down(name: &str) -> bool {
    let [left, right, left_win, right_win] = holds();
    let win = left_win || right_win;
    if !(left || right || win) {
        LIFTED.store(false, Ordering::Relaxed);
    }
    if down(VK_SHIFT) || down(VK_MENU) {
        return false;
    }
    match name {
        "right-ctrl" => right && !left && !win,
        _ => (left || right) && win,
    }
}
