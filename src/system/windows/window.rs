//! Bolo's window and the page in it, which Windows' own Edge shows. It is
//! made when it is first opened; closing it leaves Bolo running.

use std::{num::NonZeroIsize, path::PathBuf, ptr::null_mut};

use raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use serde_json::Value;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
    System::{
        LibraryLoader::GetModuleHandleW,
        Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
    },
    UI::{
        HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow},
        WindowsAndMessaging::{
            CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, IDC_ARROW, IsIconic, IsWindowVisible,
            LoadCursorW, LoadIconW, MB_ICONWARNING, MINMAXINFO, MessageBoxW, RegisterClassW,
            SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow, WM_CLOSE,
            WM_GETMINMAXINFO, WM_SETFOCUS, WNDCLASSW, WS_OVERLAPPEDWINDOW,
        },
    },
};
use wry::{
    Theme, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows,
};

use super::{wide, with};
use crate::page;

pub struct Window {
    window: HWND,
    page: WebView,
    /// What the page was told last.
    live: Value,
    /// The page is there and listens.
    ready: bool,
}

struct Handle(NonZeroIsize);

impl HasWindowHandle for Handle {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let handle = RawWindowHandle::Win32(Win32WindowHandle::new(self.0));
        // SAFETY: the window lives as long as the program.
        Ok(unsafe { WindowHandle::borrow_raw(handle) })
    }
}

unsafe extern "system" fn message(window: HWND, kind: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match kind {
        WM_CLOSE => {
            // SAFETY: our own window.
            unsafe { ShowWindow(window, SW_HIDE) };
            super::closed();
            0
        }
        WM_GETMINMAXINFO => {
            // SAFETY: Windows gives this for this message.
            unsafe {
                let dots = GetDpiForWindow(window).max(96) as i32;
                let sizes = &mut *(l as *mut MINMAXINFO);
                sizes.ptMinTrackSize.x = 780 * dots / 96;
                sizes.ptMinTrackSize.y = 520 * dots / 96;
            }
            0
        }
        WM_SETFOCUS => {
            // The keyboard is for the page.
            with(|win| win.page.as_ref().map(|page| page.page.focus()));
            0
        }
        // SAFETY: the values Windows gave.
        _ => unsafe { DefWindowProcW(window, kind, w, l) },
    }
}

fn theme(look: &str) -> Theme {
    match look {
        "light" => Theme::Light,
        "dark" => Theme::Dark,
        _ => Theme::Auto,
    }
}

fn dark(look: &str) -> bool {
    match look {
        "light" => false,
        "dark" => true,
        _ => {
            let (mut light, mut size) = (1_u32, 4_u32);
            // SAFETY: the value is as large as is said.
            unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
                    wide("AppsUseLightTheme").as_ptr(),
                    RRF_RT_REG_DWORD,
                    null_mut(),
                    (&raw mut light).cast(),
                    &mut size,
                );
            }
            light == 0
        }
    }
}

impl Window {
    /// Windows calls us again while this is made, so nothing may be held.
    pub fn new(look: &str, folder: PathBuf) -> Option<Self> {
        // SAFETY: plain calls with names that live through them.
        let window = unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let name = wide("BoloPage");
            let class = WNDCLASSW {
                lpfnWndProc: Some(message),
                hInstance: module,
                hIcon: LoadIconW(module, 1 as *const u16),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: name.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&class);
            let dots = GetDpiForSystem();
            let mut area = RECT {
                left: 0,
                top: 0,
                right: 1020 * dots as i32 / 96,
                bottom: 700 * dots as i32 / 96,
            };
            AdjustWindowRectExForDpi(&mut area, WS_OVERLAPPEDWINDOW, 0, 0, dots);
            CreateWindowExW(
                0,
                name.as_ptr(),
                wide("Bolo").as_ptr(),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                area.right - area.left,
                area.bottom - area.top,
                null_mut(),
                null_mut(),
                module,
                std::ptr::null(),
            )
        };
        let handle = Handle(NonZeroIsize::new(window as isize)?);
        let mut own = WebContext::new(Some(folder));
        let page = WebViewBuilder::new_with_web_context(&mut own)
            .with_theme(theme(look))
            .with_browser_accelerator_keys(false)
            .with_ipc_handler(|message| super::asked(message.body()))
            .with_html(page::HTML)
            .build(&handle);
        let Ok(page) = page else {
            // SAFETY: texts that live through the call.
            unsafe {
                MessageBoxW(
                    null_mut(),
                    wide("Bolo's window needs Microsoft Edge WebView2. Get it from Microsoft and open Bolo again.\n\nSpeaking in other apps works without it.").as_ptr(),
                    wide("Bolo").as_ptr(),
                    MB_ICONWARNING,
                );
            }
            return None;
        };
        let window = Self {
            window,
            page,
            live: Value::Null,
            ready: false,
        };
        window.look(look);
        Some(window)
    }

    pub fn itself(&self) -> HWND {
        self.window
    }

    pub fn visible(&self) -> bool {
        // SAFETY: plain questions about our own window.
        unsafe { IsWindowVisible(self.window) != 0 && IsIconic(self.window) == 0 }
    }

    pub fn look(&self, look: &str) {
        let _ = self.page.set_theme(theme(look));
        let dark = i32::from(dark(look));
        // SAFETY: the value lives through the call.
        unsafe {
            DwmSetWindowAttribute(
                self.window,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&raw const dark).cast(),
                4,
            );
        }
    }

    fn run(&self, news: &Value) {
        let _ = self.page.evaluate_script(&format!("bolo({news})"));
    }

    /// Everything, once the page asks for it.
    pub fn begin(&mut self, all: Value) {
        self.ready = true;
        self.live = Value::Null;
        self.run(&serde_json::json!({ "all": all }));
    }

    pub fn tell(&self, news: &Value) {
        if self.ready {
            self.run(news);
        }
    }

    /// Only when something is different.
    pub fn live(&mut self, live: Value) {
        if self.ready && self.live != live {
            self.run(&serde_json::json!({ "live": live }));
            self.live = live;
        }
    }
}

pub fn show(window: HWND) {
    // SAFETY: our own window.
    unsafe {
        ShowWindow(
            window,
            if IsIconic(window) != 0 {
                SW_RESTORE
            } else {
                SW_SHOW
            },
        );
        SetForegroundWindow(window);
    }
}
