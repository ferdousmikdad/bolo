//! Bolo on the Mac.

mod bubble;
mod launch;
mod menu;
#[cfg(debug_assertions)]
pub mod try_out;
mod window;
mod write;

use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char, c_int, c_void},
    path::{Path, PathBuf},
    ptr::NonNull,
    time::{Duration, Instant},
};

use block2::RcBlock;
use objc2::{
    MainThreadMarker,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSEvent, NSEventMask, NSEventType,
    NSRunningApplication, NSWorkspace,
};
use objc2_core_graphics::{CGEventFlags, CGEventSource, CGEventSourceStateID};
use objc2_foundation::{NSBundle, NSRunLoop, NSRunLoopCommonModes, NSTimer};

use crate::{
    app::App,
    settings::Settings,
    worker::{self, Places},
};

pub const NO_SOUND: &str = "I hear nothing. Allow Bolo in System Settings, Microphone.";
const CONTROL: &str = "Allow Bolo in System Settings, Accessibility.";
const PASSWORD: &str = "A password is being typed, so I do not listen.";
const MOVED: &str = "You changed the window. Use Copy last words in the menu.";
const FRAME: f64 = 0.03;

/// The shortcuts: name in the settings, and for the user.
pub const SHORTCUTS: [(&str, &str); 3] = [
    ("control+option", "Control + Option"),
    ("right-command", "Right Command"),
    ("fn", "Fn (Globe)"),
];

unsafe extern "C" {
    fn dlopen(path: *const c_char, how: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

pub struct Library(*mut c_void);

impl Library {
    pub fn load(folder: &Path) -> Result<Self, String> {
        const NOW_AND_LOCAL: c_int = 2 | 4;
        // It looks for this one beside itself only when it is loaded already.
        for name in ["libonnxruntime.dylib", "libsherpa-onnx-c-api.dylib"] {
            let path = folder.join(name).to_string_lossy().into_owned();
            let path = CString::new(path).map_err(|_| "Bad folder name.")?;
            // SAFETY: a whole path that ends in zero.
            let library = unsafe { dlopen(path.as_ptr(), NOW_AND_LOCAL) };
            if library.is_null() {
                return Err("A part of Bolo is missing. Install it again.".into());
            }
            if name.contains("sherpa") {
                return Ok(Self(library));
            }
        }
        unreachable!("the list above has it")
    }

    pub fn find(&self, name: &CStr) -> Result<*const c_void, String> {
        // SAFETY: loaded above and never unloaded.
        let found = unsafe { dlsym(self.0, name.as_ptr()) };
        if found.is_null() {
            return Err("A part of Bolo is of another version. Install it again.".into());
        }
        Ok(found)
    }
}

/// Inside the app; while building, in `vendor`.
pub fn places() -> Places {
    let inside = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.parent()?.to_owned()))
        .filter(|contents| contents.join("Resources/model").is_dir());
    if let Some(contents) = inside {
        return Places {
            libraries: contents.join("Frameworks"),
            model: contents.join("Resources/model"),
        };
    }
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor");
    Places {
        libraries: here.join("mac"),
        model: here.join("model"),
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn settings_file() -> PathBuf {
    home().join("Library/Application Support/Bolo/settings.txt")
}

/// All that lives on the first thread.
struct Mac {
    app: App,
    start: Instant,
    /// Runs only while something happens.
    timer: Option<Retained<NSTimer>>,
    monitor: Option<Retained<AnyObject>>,
    bubble: bubble::Bubble,
    menu: menu::Menu,
    window: window::Window,
    writer: write::Writer,
    /// The program that the words go to, from the first word on.
    front: Option<i32>,
}

thread_local! {
    static MAC: RefCell<Option<Mac>> = const { RefCell::new(None) };
}

fn with<T>(what: impl FnOnce(&mut Mac) -> T) -> Option<T> {
    // Nothing in here waits for macOS to call us again, but if it does, that
    // call is let go.
    MAC.with(|mac| mac.try_borrow_mut().ok()?.as_mut().map(what))
}

impl Mac {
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

    /// Look at the keys and draw, until nothing happens any more.
    fn wake(&mut self) {
        if self.timer.is_none() && self.app.busy() {
            self.timer = Some(every(FRAME, || {
                with(Mac::frame);
            }));
        }
    }

    fn frame(&mut self) {
        let now = self.now();
        self.app
            .keys(shortcut_down(&self.app.settings.shortcut), now);
        let heard = self.app.hears();
        let words = self.app.tick(now, ready);
        if self.app.hears() && !heard {
            self.front = None;
        }
        if let Some(words) = words {
            let here = front();
            let why = if *self.front.get_or_insert(here.unwrap_or(0)) != here.unwrap_or(0) {
                Some(MOVED)
            } else if secret() {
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
        self.menu.hears(self.app.hears());
        if !self.app.busy()
            && let Some(timer) = self.timer.take()
        {
            timer.invalidate();
        }
    }

    /// The keys can be seen as soon as Accessibility is allowed.
    fn watch(&mut self) -> bool {
        if self.monitor.is_none() && write::allowed() {
            let mask = NSEventMask::FlagsChanged | NSEventMask::KeyDown;
            let block = RcBlock::new(|event: NonNull<NSEvent>| {
                // SAFETY: macOS gives a live event.
                let event = unsafe { event.as_ref() };
                // What Bolo writes comes by here too.
                if write::is_ours(event) {
                    return;
                }
                let kind = event.r#type();
                with(|mac| {
                    // Which key it was is not asked.
                    if kind == NSEventType::KeyDown {
                        mac.app.other_key();
                    } else {
                        let now = mac.now();
                        let down = shortcut_down(&mac.app.settings.shortcut);
                        if mac.timer.is_none() {
                            mac.app.keys(down, now);
                        }
                    }
                    mac.wake();
                });
            });
            self.monitor = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &block);
        }
        self.monitor.is_some()
    }
}

fn every(seconds: f64, what: impl Fn() + 'static) -> Retained<NSTimer> {
    let block = RcBlock::new(move |_: NonNull<NSTimer>| what());
    // SAFETY: made and called on the first thread only.
    unsafe {
        let timer = NSTimer::timerWithTimeInterval_repeats_block(seconds, true, &block);
        // Also while a menu is open.
        NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
        timer
    }
}

const MODIFIERS: CGEventFlags = CGEventFlags(
    CGEventFlags::MaskControl.0
        | CGEventFlags::MaskAlternate.0
        | CGEventFlags::MaskShift.0
        | CGEventFlags::MaskCommand.0
        | CGEventFlags::MaskSecondaryFn.0,
);

fn held() -> CGEventFlags {
    CGEventSource::flags_state(CGEventSourceStateID::HIDSystemState) & MODIFIERS
}

/// Whether the keys of the shortcut are down, and no other such key.
fn shortcut_down(name: &str) -> bool {
    const RIGHT_COMMAND: u16 = 54;
    let held = held();
    match name {
        "fn" => held == CGEventFlags::MaskSecondaryFn,
        "right-command" => {
            held == CGEventFlags::MaskCommand
                && CGEventSource::key_state(CGEventSourceStateID::HIDSystemState, RIGHT_COMMAND)
        }
        _ => held == CGEventFlags::MaskControl | CGEventFlags::MaskAlternate,
    }
}

fn secret() -> bool {
    // SAFETY: a plain question.
    unsafe { IsSecureEventInputEnabled() != 0 }
}

/// Why it may not hear now.
fn ready() -> Result<(), String> {
    if !write::allowed() {
        return Err(CONTROL.into());
    }
    if secret() {
        return Err(PASSWORD.into());
    }
    if menu::microphone_refused() {
        return Err(NO_SOUND.into());
    }
    Ok(())
}

fn front() -> Option<i32> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    Some(app.processIdentifier())
}

/// This one takes the place of a Bolo that runs from another folder, as an
/// older one does after an update.
fn end_others() {
    let Some(id) = NSBundle::mainBundle().bundleIdentifier() else {
        return;
    };
    let ours = std::process::id() as i32;
    let others = || {
        let all = NSRunningApplication::runningApplicationsWithBundleIdentifier(&id);
        all.iter()
            .filter(|one| one.processIdentifier() != ours)
            .collect::<Vec<_>>()
    };
    for one in others() {
        one.terminate();
    }
    for _ in 0..30 {
        if others().is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    for one in others() {
        one.forceTerminate();
    }
}

pub fn run() {
    let mtm = MainThreadMarker::new().expect("main runs on the first thread");
    end_others();
    let application = NSApplication::sharedApplication(mtm);
    // No icon in the Dock.
    application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let start = launch::Start::new(mtm);
    application.setDelegate(Some(ProtocolObject::from_ref(&*start)));
    application.run();
}

/// Only once macOS is done with starting us: an icon made before that is
/// never shown.
fn launched(mtm: MainThreadMarker) {
    let settings = Settings::read(&settings_file());
    let first = !settings.known;
    let (jobs, now) = worker::start(places());
    let menu = menu::Menu::new(mtm);
    let window = window::Window::new(mtm, menu.target());
    let mut mac = Mac {
        app: App::new(settings, jobs, now),
        start: Instant::now(),
        timer: None,
        monitor: None,
        bubble: bubble::Bubble::new(mtm),
        menu,
        window,
        writer: write::Writer::new(),
        front: None,
    };
    if menu::installed() && (first || menu::starts_with_computer()) {
        // Also after an update, as its place may be new.
        menu::start_with_computer(true);
    }
    if first && menu::installed() {
        mac.app.settings.known = true;
        mac.save();
    }
    mac.menu.look(mac.app.settings.on);
    menu::ask_microphone();
    let quiet = std::env::args().any(|word| word == "--quiet");
    let seen = mac.watch();
    if !seen {
        write::ask();
    }
    if !quiet {
        mac.window.open(&mac.app);
    } else if seen {
        hello(&mut mac);
    } else {
        mac.note(CONTROL);
    }
    MAC.with(|all| *all.borrow_mut() = Some(mac));
    if !seen {
        wait_for_permission();
    }
}

/// The user opened Bolo while it runs.
fn opened_again() {
    with(|mac| mac.window.open(&mac.app));
}

fn hello(mac: &mut Mac) {
    let keys = shortcut_name(&mac.app.settings.shortcut);
    mac.note(&format!("Bolo is ready. Hold {keys} and speak."));
}

/// Pictures of the bubble in this folder, without showing it.
#[cfg(debug_assertions)]
pub fn pictures(folder: &Path) {
    let mtm = MainThreadMarker::new().expect("main runs on the first thread");
    NSApplication::sharedApplication(mtm);
    let mut bubble = bubble::Bubble::new(mtm);
    let notes = [
        ("speak", "Speak…", Some(0.1)),
        ("words", "", Some(0.9)),
        (
            "note",
            "Bolo is ready. Hold Control + Option and speak.",
            None,
        ),
    ];
    for (name, words, level) in notes {
        let words = words.into();
        bubble.draw(&crate::app::Shown { words, level });
        let _ = std::fs::write(folder.join(format!("{name}.png")), bubble.picture());
    }
    let menu = menu::Menu::new(mtm);
    let window = window::Window::new(mtm, menu.target());
    let (jobs, now) = worker::start(places());
    window.fill(&App::new(Settings::default(), jobs, now));
    let _ = std::fs::write(
        folder.join("window.png"),
        bubble::picture_of(&window.view()),
    );
}

pub fn shortcut_name(name: &str) -> &'static str {
    let found = SHORTCUTS.iter().find(|(one, _)| *one == name);
    found.unwrap_or(&SHORTCUTS[0]).1
}

/// Look once a second until it is allowed, then never again.
fn wait_for_permission() {
    let timer: std::rc::Rc<RefCell<Option<Retained<NSTimer>>>> = std::rc::Rc::default();
    let own = timer.clone();
    *timer.borrow_mut() = Some(every(1.0, move || {
        let seen = with(|mac| {
            let seen = mac.watch();
            if seen {
                hello(mac);
                mac.window.refresh(&mac.app);
            }
            seen
        });
        if seen == Some(true)
            && let Some(timer) = own.borrow_mut().take()
        {
            timer.invalidate();
        }
    }));
}
