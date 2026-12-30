//! Bolo on Windows.

mod bubble;
mod keys;
mod menu;
mod write;

use std::{
    cell::RefCell,
    ffi::{CStr, c_void},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};

use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HMODULE, HWND, LPARAM, LRESULT, WPARAM},
    System::{
        LibraryLoader::{
            GetModuleHandleW, GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
        },
        Threading::CreateMutexW,
    },
    UI::{
        HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
        WindowsAndMessaging::{
            ASFW_ANY, AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyWindow,
            DispatchMessageW, FindWindowW, GetForegroundWindow, GetMessageW, KillTimer, MSG,
            PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetTimer,
            TranslateMessage, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONUP,
            WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_POPUP,
        },
    },
};

use crate::{
    app::App,
    settings::Settings,
    worker::{self, Places},
};

pub const NO_SOUND: &str =
    "I hear nothing. Allow the microphone in Windows Settings, Privacy, Microphone.";
const PASSWORD: &str = "A password is being typed, so I do not listen.";
const MOVED: &str = "You changed the window. Use Copy last words in the menu.";

pub const SHORTCUTS: [(&str, &str); 2] = [("ctrl+win", "Ctrl + Win"), ("right-ctrl", "Right Ctrl")];

/// From the watcher: one of the shortcut's keys changed, or another key.
const KEYS: u32 = WM_APP + 1;
const OTHER: u32 = WM_APP + 2;
/// From the icon near the clock.
const ICON: u32 = WM_APP + 3;
/// The user opened Bolo while it runs.
const OPEN: u32 = WM_APP + 4;
const FRAME: usize = 1;

pub struct Library(HMODULE);

impl Library {
    pub fn load(folder: &Path) -> Result<Self, String> {
        let mut last = null_mut();
        // Ours first: Windows has an older onnxruntime of its own.
        for name in ["onnxruntime.dll", "sherpa-onnx-c-api.dll"] {
            let path: Vec<u16> = folder
                .join(name)
                .as_os_str()
                .encode_wide()
                .chain([0])
                .collect();
            // SAFETY: a whole path that ends in zero.
            last =
                unsafe { LoadLibraryExW(path.as_ptr(), null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
            if last.is_null() {
                return Err("A part of Bolo is missing. Install it again.".into());
            }
        }
        Ok(Self(last))
    }

    pub fn find(&self, name: &CStr) -> Result<*const c_void, String> {
        // SAFETY: loaded above and never unloaded.
        unsafe { GetProcAddress(self.0, name.as_ptr().cast()) }
            .map(|found| found as *const c_void)
            .ok_or_else(|| "A part of Bolo is of another version. Install it again.".into())
    }
}

fn folder() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.to_owned()))
        .unwrap_or_default()
}

/// Beside the program; while building, in `vendor`.
pub fn places() -> Places {
    let here = folder();
    if here.join("model").is_dir() {
        return Places {
            model: here.join("model"),
            libraries: here,
        };
    }
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor");
    Places {
        libraries: here.join("windows"),
        model: here.join("model"),
    }
}

fn settings_file() -> PathBuf {
    let data = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_default();
    data.join("Bolo").join("settings.txt")
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// All that lives on the first thread.
struct Win {
    app: App,
    start: Instant,
    window: HWND,
    ticks: bool,
    bubble: bubble::Bubble,
    /// The window that the words go to, from the first word on.
    front: Option<isize>,
    writer: write::Writer,
    icon: menu::Icon,
}

thread_local! {
    static WIN: RefCell<Option<Win>> = const { RefCell::new(None) };
}

fn with<T>(what: impl FnOnce(&mut Win) -> T) -> Option<T> {
    // Windows calls us again inside some calls: that one is let go.
    WIN.with(|win| win.try_borrow_mut().ok()?.as_mut().map(what))
}

impl Win {
    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    fn save(&self) {
        self.app.settings.save(&settings_file());
    }

    fn note(&mut self, words: &str) {
        let now = self.now();
        self.app.note(words, now);
        self.wake();
    }

    fn wake(&mut self) {
        if !self.ticks && self.app.busy() {
            self.ticks = true;
            // SAFETY: our own window.
            unsafe { SetTimer(self.window, FRAME, 30, None) };
        }
    }

    fn frame(&mut self) {
        let now = self.now();
        let heard = self.app.hears();
        let down = keys::shortcut_down(&self.app.settings.shortcut);
        self.app.keys(down, now);
        let words = self.app.tick(now, || {
            if write::secret() {
                Err(PASSWORD.into())
            } else {
                Ok(())
            }
        });
        if self.app.hears() && !heard {
            // Else what is written while they are held becomes shortcuts.
            keys::lift();
            self.front = None;
        }
        if let Some(words) = words {
            let here = front();
            let why = if *self.front.get_or_insert(here) != here {
                Some(MOVED)
            } else if write::secret() {
                Some(PASSWORD)
            } else {
                None
            };
            if let Some(why) = why {
                self.app.stop();
                self.app.note(why, now);
            } else {
                self.writer.write(words);
            }
        }
        self.bubble.show(self.app.shown().as_ref());
        self.icon.look(self.app.hears(), self.app.settings.on);
        if !self.app.busy() && self.ticks {
            self.ticks = false;
            // SAFETY: our own window and timer.
            unsafe { KillTimer(self.window, FRAME) };
        }
    }
}

fn front() -> isize {
    // SAFETY: a plain question.
    unsafe { GetForegroundWindow() as isize }
}

pub fn shortcut_name(name: &str) -> &'static str {
    let found = SHORTCUTS.iter().find(|(one, _)| *one == name);
    found.unwrap_or(&SHORTCUTS[0]).1
}

unsafe extern "system" fn message(window: HWND, kind: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match kind {
        KEYS => {
            with(|win| {
                if !win.ticks {
                    let down = keys::shortcut_down(&win.app.settings.shortcut);
                    let now = win.now();
                    win.app.keys(down, now);
                }
                win.wake();
            });
        }
        OTHER => {
            with(|win| win.app.other_key());
        }
        WM_TIMER if w == FRAME => {
            with(Win::frame);
        }
        ICON if matches!(l as u32, WM_LBUTTONUP | WM_RBUTTONUP | WM_CONTEXTMENU) => {
            menu::open(window);
        }
        OPEN => menu::open(window),
        WM_CLOSE => {
            // SAFETY: our own window.
            unsafe { DestroyWindow(window) };
        }
        WM_DESTROY => {
            with(|win| win.icon.remove());
            // SAFETY: a plain call.
            unsafe { PostQuitMessage(0) };
        }
        // Explorer started again and forgot the icon.
        _ if kind != 0 && kind == menu::taskbar_made() => {
            with(|win| win.icon.add());
        }
        // SAFETY: the values Windows gave.
        _ => return unsafe { DefWindowProcW(window, kind, w, l) },
    }
    0
}

pub fn run() {
    // SAFETY: plain calls with names that live through them. The mutex and
    // the window live as long as the program.
    let window = unsafe {
        CreateMutexW(null(), 0, wide("Local\\Bolo").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // It runs, but its icon may be hidden: show its menu.
            let window = FindWindowW(wide("BoloWindow").as_ptr(), null());
            AllowSetForegroundWindow(ASFW_ANY);
            PostMessageW(window, OPEN, 0, 0);
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let module = GetModuleHandleW(null());
        let name = wide("BoloWindow");
        let class = WNDCLASSW {
            lpfnWndProc: Some(message),
            hInstance: module,
            lpszClassName: name.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            0,
            name.as_ptr(),
            wide("Bolo").as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            module,
            null(),
        )
    };
    if window.is_null() {
        return;
    }
    let (jobs, now) = worker::start(places());
    let mut win = Win {
        app: App::new(Settings::read(&settings_file()), jobs, now),
        start: Instant::now(),
        window,
        ticks: false,
        bubble: bubble::Bubble::new(),
        front: None,
        writer: write::Writer::new(),
        icon: menu::Icon::new(window),
    };
    if !win.app.settings.known && menu::installed() {
        menu::start_with_computer(true);
        win.app.settings.known = true;
        win.save();
    }
    win.icon.add();
    let name = shortcut_name(&win.app.settings.shortcut);
    if keys::watch(window) {
        win.note(&format!("Bolo is ready. Hold {name} and speak."));
    } else {
        win.note("I cannot see the shortcut. Start Bolo again.");
    }
    WIN.with(|all| *all.borrow_mut() = Some(win));
    // SAFETY: the message is owned and lives through each call.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn registered(name: &str) -> u32 {
    // SAFETY: the name ends in zero.
    unsafe { RegisterWindowMessageW(wide(name).as_ptr()) }
}
