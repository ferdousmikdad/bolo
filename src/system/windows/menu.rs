//! The icon near the clock and its menu, made new each time it opens.

use std::{
    ptr::{null, null_mut},
    sync::OnceLock,
};

use windows_sys::Win32::{
    Foundation::{GlobalFree, HWND, POINT},
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
        LibraryLoader::GetModuleHandleW,
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
        Registry::{
            HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
            RegSetKeyValueW,
        },
    },
    UI::{
        Shell::{
            NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
            Shell_NotifyIconW,
        },
        WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, DestroyMenu, DestroyWindow, GetCursorPos, HICON, HMENU,
            LoadIconW, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, PostMessageW,
            SetForegroundWindow, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
            TrackPopupMenu, WM_NULL,
        },
    },
};

use super::{ICON, SHORTCUTS, folder, registered, wide, with};
use crate::{mic, shortcut::Shortcut};

const TURN: usize = 1;
const COPY: usize = 2;
const START: usize = 3;
const QUIT: usize = 4;
const OPEN: usize = 5;
const FREE: usize = 6;
const SHORTCUT: usize = 100;
const MICROPHONE: usize = 200;

pub struct Icon {
    window: HWND,
    pictures: [HICON; 2],
    /// Hears, is on.
    now: (bool, bool),
}

impl Icon {
    pub fn new(window: HWND) -> Self {
        // SAFETY: the two pictures are in our own program.
        let load =
            |number: usize| unsafe { LoadIconW(GetModuleHandleW(null()), number as *const u16) };
        Self {
            window,
            pictures: [load(1), load(2)],
            now: (false, true),
        }
    }

    fn tell(&self, what: u32) {
        let (hears, on) = self.now;
        // SAFETY: zero is right for what is not set.
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.window;
        data.uID = 1;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = ICON;
        data.hIcon = self.pictures[usize::from(hears)];
        let tip = if on { "Bolo" } else { "Bolo (off)" };
        for (place, unit) in data.szTip.iter_mut().zip(tip.encode_utf16()) {
            *place = unit;
        }
        // SAFETY: the data lives through the call.
        unsafe { Shell_NotifyIconW(what, &data) };
    }

    pub fn add(&self) {
        self.tell(NIM_ADD);
    }

    pub fn remove(&self) {
        self.tell(NIM_DELETE);
    }

    pub fn look(&mut self, hears: bool, on: bool) {
        if self.now != (hears, on) {
            self.now = (hears, on);
            self.tell(NIM_MODIFY);
        }
    }
}

/// The message when Explorer makes the taskbar anew.
pub fn taskbar_made() -> u32 {
    static NAME: OnceLock<u32> = OnceLock::new();
    *NAME.get_or_init(|| registered("TaskbarCreated"))
}

fn add(menu: HMENU, id: usize, title: &str, on: bool, can: bool) {
    let mut flags = MF_STRING;
    if on {
        flags |= MF_CHECKED;
    }
    if !can {
        flags |= MF_GRAYED;
    }
    // A single & would underline a letter.
    let title = wide(&title.replace('&', "&&"));
    // SAFETY: the title is copied.
    unsafe { AppendMenuW(menu, flags, id, title.as_ptr()) };
}

pub fn open(window: HWND) {
    let microphones = mic::all();
    let Some((settings, last, keys, how)) = with(|win| {
        let app = &win.app;
        let last = app.last().to_owned();
        (app.settings.clone(), last, app.shortcut(), app.how())
    }) else {
        return;
    };
    let mut shortcuts = SHORTCUTS.map(Shortcut::chosen).to_vec();
    if !shortcuts.contains(&keys) {
        shortcuts.push(keys);
    }
    // SAFETY: the menus are ours; the last call takes them all away.
    let chosen = unsafe {
        let menu = CreatePopupMenu();
        let line = || AppendMenuW(menu, MF_SEPARATOR, 0, null());
        add(menu, 0, &how, false, false);
        line();
        add(menu, OPEN, "Open Bolo", false, true);
        add(menu, TURN, "On", settings.on, true);
        let list = CreatePopupMenu();
        for (i, one) in shortcuts.iter().enumerate() {
            add(list, SHORTCUT + i, &one.title(), *one == keys, true);
        }
        AppendMenuW(menu, MF_POPUP, list as usize, wide("Shortcut").as_ptr());
        let free = settings.hands_free;
        add(menu, FREE, "Press once to start and stop", free, true);
        let list = CreatePopupMenu();
        let known = microphones.iter().any(|(_, id)| *id == settings.microphone);
        add(list, MICROPHONE, "The computer's choice", !known, true);
        for (i, (name, id)) in microphones.iter().enumerate() {
            add(
                list,
                MICROPHONE + 1 + i,
                name,
                *id == settings.microphone,
                true,
            );
        }
        AppendMenuW(menu, MF_POPUP, list as usize, wide("Microphone").as_ptr());
        add(menu, COPY, "Copy last words", false, !last.is_empty());
        add(
            menu,
            START,
            "Start with the computer",
            starts_with_computer(),
            true,
        );
        line();
        add(menu, QUIT, "Quit Bolo", false, true);
        let mut at: POINT = std::mem::zeroed();
        GetCursorPos(&mut at);
        // Else it stays open when the user clicks beside it.
        SetForegroundWindow(window);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            at.x,
            at.y,
            0,
            window,
            null(),
        );
        PostMessageW(window, WM_NULL, 0, 0);
        DestroyMenu(menu);
        usize::try_from(chosen).unwrap_or(0)
    };
    match chosen {
        TURN => {
            with(|win| {
                win.app.settings.on = !win.app.settings.on;
                win.app.save();
                win.refresh();
            });
        }
        FREE => {
            with(|win| {
                win.app.settings.hands_free = !win.app.settings.hands_free;
                win.app.save();
                win.refresh();
            });
        }
        OPEN => super::open(),
        COPY => copy(window, &last),
        START => {
            start_with_computer(!starts_with_computer());
            with(super::Win::refresh);
        }
        // SAFETY: our own window.
        QUIT => unsafe {
            DestroyWindow(window);
        },
        MICROPHONE.. => {
            let id = (chosen - MICROPHONE)
                .checked_sub(1)
                .and_then(|i| microphones.get(i))
                .map(|(_, id)| id.clone());
            with(|win| {
                win.app.settings.microphone = id.unwrap_or_default();
                win.app.save();
                win.refresh();
            });
        }
        SHORTCUT.. => {
            if let Some(keys) = shortcuts.get(chosen - SHORTCUT) {
                with(|win| {
                    win.app.settings.shortcut = keys.name();
                    win.app.save();
                    win.refresh();
                });
            }
        }
        _ => {}
    }
}

pub fn copy(window: HWND, words: &str) {
    const UNICODE_TEXT: u32 = 13;
    let words = wide(words);
    // SAFETY: the memory is as long as the words, and Windows owns it once
    // the clipboard took it.
    unsafe {
        if OpenClipboard(window) == 0 {
            return;
        }
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, size_of_val(&words[..]));
        let place = GlobalLock(memory).cast::<u16>();
        if !place.is_null() {
            place.copy_from_nonoverlapping(words.as_ptr(), words.len());
            GlobalUnlock(memory);
            if SetClipboardData(UNICODE_TEXT, memory).is_null() {
                GlobalFree(memory);
            }
        }
        CloseClipboard();
    }
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// In its lasting place, not where it was built.
pub fn installed() -> bool {
    folder().join("Uninstall.exe").is_file()
}

pub fn starts_with_computer() -> bool {
    // SAFETY: names that live through the call; only whether it is there.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(RUN).as_ptr(),
            wide("Bolo").as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            null_mut(),
        ) == 0
    }
}

pub fn start_with_computer(on: bool) {
    let (key, name) = (wide(RUN), wide("Bolo"));
    let path = format!("\"{}\" --quiet", folder().join("bolo.exe").display());
    let path = wide(&path);
    // SAFETY: names and value live through the calls.
    unsafe {
        if on {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                path.as_ptr().cast(),
                size_of_val(&path[..]) as u32,
            );
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
        }
    }
}
