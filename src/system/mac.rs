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
    path::PathBuf,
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
    app::{App, Places},
    page::{self, Around, Ask, System},
};

pub const NO_SOUND: &str = "I hear nothing. Allow Bolo in System Settings, Microphone.";
const CONTROL: &str = "Allow Bolo in System Settings, Accessibility.";
const PASSWORD: &str = "A password is being typed, so I do not listen.";
const MOVED: &str = "You changed the window. The words are in Bolo's window.";
const FRAME: f64 = 0.03;

/// The shortcuts: name in the settings, and for the user.
pub const SHORTCUTS: [(&str, &str); 3] = [
    ("control+option", "Control + Option"),
    ("right-command", "Right Command"),
    ("fn", "Fn (Globe)"),
];

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// All in one folder of the user's own.
pub fn places() -> Places {
    let folder = home().join("Library/Application Support/Bolo");
    // To try things without touching the user's own.
    #[cfg(debug_assertions)]
    let folder = std::env::var_os("BOLO_FOLDER").map_or(folder, PathBuf::from);
    Places {
        settings: folder.join("settings.txt"),
        words: folder.join("words.json"),
        languages: folder.join("languages"),
    }
}

/// All that lives on the first thread.
struct Mac {
    app: App,
    start: Instant,
    /// Runs only while something happens.
    timer: Option<Retained<NSTimer>>,
    monitor: Option<Retained<AnyObject>>,
    /// The same for keys pressed in Bolo's own window.
    _own: Option<Retained<AnyObject>>,
    bubble: bubble::Bubble,
    menu: menu::Menu,
    /// Made when it is first opened.
    window: Option<window::Window>,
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
        let front = front();
        // Then the words are for Bolo's own window.
        let ours = self.app.by_hand() || front == Some(std::process::id() as i32);
        let words = self.app.tick(now, || ready(ours));
        if self.app.hears() && !heard {
            self.front = front;
        }
        if let Some(words) = words
            && !ours
        {
            let why = if self.front != front {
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
        let shown = self.app.shown().filter(|_| !(ours && self.visible()));
        self.bubble.show(shown.as_ref());
        self.menu.hears(self.app.hears());
        self.show();
        if !self.app.busy()
            && let Some(timer) = self.timer.take()
        {
            timer.invalidate();
        }
    }

    fn visible(&self) -> bool {
        self.window.as_ref().is_some_and(window::Window::visible)
    }

    /// Tell the page what is new.
    fn show(&mut self) {
        let news = self.app.news();
        if let Some(window) = &mut self.window {
            for one in news {
                window.tell(&one);
            }
            window.live(page::live(&self.app));
        }
    }

    fn open(&mut self, mtm: MainThreadMarker) {
        let window = self.window.get_or_insert_with(|| {
            let window = window::Window::new(mtm);
            window.look(&self.app.settings.look);
            window
        });
        window.open();
        self.refresh();
    }

    /// Show the choices as they are now.
    fn refresh(&self) {
        self.menu.look(self.app.settings.on);
        if let Some(window) = &self.window {
            window.look(&self.app.settings.look);
            let choices = page::choices(&self.app, &around());
            window.tell(&serde_json::json!({ "choices": choices }));
        }
    }

    fn keys_changed(&mut self, kind: NSEventType) {
        // Which key it was is not asked.
        if kind == NSEventType::KeyDown {
            self.app.other_key();
        } else if self.timer.is_none() {
            let down = shortcut_down(&self.app.settings.shortcut);
            self.app.keys(down, self.now());
        }
        self.wake();
    }

    /// The keys can be seen as soon as Accessibility is allowed.
    fn watch(&mut self) -> bool {
        if self.monitor.is_none() && write::allowed() {
            let block = RcBlock::new(|event: NonNull<NSEvent>| {
                // SAFETY: macOS gives a live event.
                let event = unsafe { event.as_ref() };
                // What Bolo writes comes by here too.
                if !write::is_ours(event) {
                    with(|mac| mac.keys_changed(event.r#type()));
                }
            });
            self.monitor = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(KEYS, &block);
        }
        self.monitor.is_some()
    }
}

const KEYS: NSEventMask = NSEventMask(NSEventMask::FlagsChanged.0 | NSEventMask::KeyDown.0);

/// The shortcut also works in Bolo's own window, with no permission.
fn watch_own() -> Option<Retained<AnyObject>> {
    let block = RcBlock::new(|event: NonNull<NSEvent>| {
        // SAFETY: macOS gives a live event.
        let kind = unsafe { event.as_ref() }.r#type();
        with(|mac| mac.keys_changed(kind));
        event.as_ptr()
    });
    // SAFETY: each event is given back as it came.
    unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(KEYS, &block) }
}

fn around() -> Around {
    Around {
        name: "mac",
        shortcuts: SHORTCUTS.to_vec(),
        starts: menu::starts_with_computer(),
        missing: menu::missing().map(|(what, _)| what),
    }
}

/// The window was closed. If the user spoke into it, what was said is still
/// written.
fn closed() {
    with(|mac| {
        if mac.app.by_hand() {
            mac.app.ask(Ask::End, mac.now());
        }
    });
}

/// The user did something on the page.
fn asked(text: &str) {
    let Ok(ask) = serde_json::from_str::<Ask>(text) else {
        return;
    };
    let ready = matches!(ask, Ask::Ready);
    let chosen = matches!(
        ask,
        Ask::Language { .. }
            | Ask::On
            | Ask::Shortcut { .. }
            | Ask::Microphone { .. }
            | Ask::Look { .. }
    );
    let left = with(|mac| {
        let left = mac.app.ask(ask, mac.now());
        if ready && let Some(window) = &mut mac.window {
            // All of it is new to the page.
            mac.app.news();
            window.begin(page::all(&mac.app, &around()));
        }
        if chosen {
            mac.refresh();
        }
        mac.wake();
        mac.show();
        left
    });
    // Outside, as macOS may call us again in these.
    match left.flatten() {
        None => {}
        Some(System::Copy { text }) => menu::copy(&text),
        Some(System::Start) => {
            menu::start_with_computer(!menu::starts_with_computer());
            with(|mac| mac.refresh());
        }
        Some(System::Allow) => menu::allow_next(),
        Some(System::Drag) => {
            let window = with(|mac| mac.window.as_ref().map(window::Window::itself));
            if let Some(window) = window.flatten() {
                window::drag(&window);
            }
        }
        Some(System::Quit) => {
            if let Some(mtm) = MainThreadMarker::new() {
                NSApplication::sharedApplication(mtm).terminate(None);
            }
        }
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

/// Why it may not hear now. `ours`: the words stay in Bolo's window.
fn ready(ours: bool) -> Result<(), String> {
    if !ours && !write::allowed() {
        return Err(CONTROL.into());
    }
    if !ours && secret() {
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
    // No icon in the Dock until its window is opened.
    application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let start = launch::Start::new(mtm);
    application.setDelegate(Some(ProtocolObject::from_ref(&*start)));
    application.run();
}

/// Only once macOS is done with starting us: an icon made before that is
/// never shown.
fn launched(mtm: MainThreadMarker) {
    let app = App::new(places());
    let first = !app.settings.known;
    app.bring();
    let mut mac = Mac {
        app,
        start: Instant::now(),
        timer: None,
        monitor: None,
        _own: watch_own(),
        bubble: bubble::Bubble::new(mtm),
        menu: menu::Menu::new(mtm),
        window: None,
        writer: write::Writer::new(),
        front: None,
    };
    if menu::installed() && (first || menu::starts_with_computer()) {
        // Also after an update, as its place may be new.
        menu::start_with_computer(true);
    }
    if first && menu::installed() {
        mac.app.settings.known = true;
        mac.app.save();
    }
    mac.menu.look(mac.app.settings.on);
    menu::ask_microphone();
    let quiet = std::env::args().any(|word| word == "--quiet");
    let seen = mac.watch();
    if !seen {
        write::ask();
    }
    if !quiet {
        mac.open(mtm);
    } else if seen {
        hello(&mut mac);
    } else {
        mac.note(CONTROL);
    }
    mac.wake();
    #[cfg(debug_assertions)]
    try_out::pictures();
    MAC.with(|all| *all.borrow_mut() = Some(mac));
    if !seen {
        wait_for_permission();
    }
}

/// The user opened Bolo while it runs.
fn opened_again(mtm: MainThreadMarker) {
    with(|mac| mac.open(mtm));
}

fn hello(mac: &mut Mac) {
    let keys = shortcut_name(&mac.app.settings.shortcut);
    mac.note(&format!("Bolo is ready. Hold {keys} and speak."));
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
                mac.refresh();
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
