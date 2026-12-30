//! Writing where the cursor is, as if it was typed.

use std::{sync::mpsc::sync_channel, thread, time::Duration};

use windows::Win32::{
    System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
    UI::Accessibility::{CUIAutomation, IUIAutomation},
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput,
};

use super::keys;

fn event(key: u16, unit: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: unit,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(events: &[INPUT]) {
    // SAFETY: the list and its size are right.
    unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
}

/// A key that no program knows: Windows then takes the Windows key as part of
/// a shortcut.
pub fn hide_from_start() {
    const NOTHING: u16 = 0xE8;
    send(&[event(NOTHING, 0, 0), event(NOTHING, 0, KEYEVENTF_KEYUP)]);
}

pub fn write(words: String) {
    thread::spawn(move || {
        // The user's own keys would make shortcuts of it.
        for _ in 0..150 {
            if !keys::any_held() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        for letter in words.chars() {
            let mut units = [0; 2];
            let events: Vec<INPUT> = letter
                .encode_utf16(&mut units)
                .iter()
                .flat_map(|unit| {
                    [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP]
                        .map(|flags| event(0, *unit, flags))
                })
                .collect();
            send(&events);
            // Some apps lose letters that come all at once.
            thread::sleep(Duration::from_millis(1));
        }
    });
}

/// Whether a password field has the keyboard. An app that does not answer
/// soon counts as no.
pub fn secret() -> bool {
    let (tell, told) = sync_channel(1);
    thread::spawn(move || {
        // SAFETY: plain calls; COM is made ready on this thread first.
        let is = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .and_then(|all| all.GetFocusedElement()?.CurrentIsPassword())
        };
        let _ = tell.send(is.is_ok_and(|is| is.as_bool()));
    });
    told.recv_timeout(Duration::from_millis(250))
        .unwrap_or(false)
}
