//! Writing where the cursor is, as if it was typed.

use std::{thread, time::Duration};

use objc2_core_foundation::{CFBoolean, CFDictionary, CFString, CFType};
use objc2_core_graphics::{CGEvent, CGEventFlags, CGEventTapLocation};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: *const CFDictionary<CFString, CFType>) -> u8;
}

pub fn allowed() -> bool {
    // SAFETY: a plain question.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// macOS shows its own question, and puts Bolo in the list.
pub fn ask() {
    let ask = CFString::from_static_str("AXTrustedCheckOptionPrompt");
    let yes: &CFType = CFBoolean::new(true);
    let options = CFDictionary::from_slices(&[&*ask], &[yes]);
    // SAFETY: the options live through the call.
    unsafe { AXIsProcessTrustedWithOptions(&*options) };
}

pub fn write(words: String) {
    thread::spawn(move || {
        // The user's own keys would make shortcuts of it.
        for _ in 0..150 {
            if super::held().0 == 0 {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        for letter in words.chars() {
            key(letter);
            // Some apps lose letters that come all at once.
            thread::sleep(Duration::from_micros(1500));
        }
    });
}

fn key(letter: char) {
    let mut units = [0; 2];
    let units = letter.encode_utf16(&mut units);
    for down in [true, false] {
        let Some(event) = CGEvent::new_keyboard_event(None, 0, down) else {
            return;
        };
        CGEvent::set_flags(Some(&event), CGEventFlags::empty());
        // SAFETY: the length is that of the units passed.
        unsafe {
            CGEvent::keyboard_set_unicode_string(Some(&event), units.len() as _, units.as_ptr());
        }
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    }
}
