//! Bolo's small window: the same choices as the menu, for when the icon is
//! hidden. It comes when the user opens Bolo; closing it leaves Bolo running.

use objc2::{
    MainThreadMarker, MainThreadOnly,
    rc::Retained,
    runtime::{AnyObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSButton, NSColor, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSImageView, NSMenu, NSMenuItem, NSPopUpButton, NSSwitch,
    NSTextField, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, ns_string};

use super::{SHORTCUTS, menu, shortcut_name};
use crate::{app::App, mic};

const WIDE: f64 = 400.0;
const HIGH: f64 = 348.0;
const SIDE: f64 = 24.0;

pub struct Window {
    window: Retained<NSWindow>,
    state: Retained<NSTextField>,
    allow: Retained<NSButton>,
    on: Retained<NSSwitch>,
    shortcut: Retained<NSPopUpButton>,
    microphone: Retained<NSPopUpButton>,
    start: Retained<NSSwitch>,
    copy: Retained<NSButton>,
    target: Retained<AnyObject>,
}

fn rect(x: f64, y: f64, wide: f64, high: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(wide, high))
}

impl Window {
    pub fn new(mtm: MainThreadMarker, target: Retained<AnyObject>) -> Self {
        // SAFETY: the usual way to make a window. It is kept, so closing it
        // must not free it.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                rect(0.0, 0.0, WIDE, HIGH),
                NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.setTitle(ns_string!("Bolo"));
        let view = NSView::initWithFrame(NSView::alloc(mtm), rect(0.0, 0.0, WIDE, HIGH));
        window.setContentView(Some(&view));

        let label = |text: &str, frame: NSRect, size: f64, bold: bool| {
            let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
            label.setFrame(frame);
            let font = if bold {
                NSFont::boldSystemFontOfSize(size)
            } else {
                NSFont::systemFontOfSize(size)
            };
            label.setFont(Some(&font));
            view.addSubview(&label);
            label
        };
        let icon = NSImageView::initWithFrame(
            NSImageView::alloc(mtm),
            rect(SIDE - 6.0, HIGH - 80.0, 64.0, 64.0),
        );
        let picture = NSApplication::sharedApplication(mtm).applicationIconImage();
        icon.setImage(picture.as_deref());
        view.addSubview(&icon);
        label("Bolo", rect(90.0, HIGH - 48.0, 280.0, 24.0), 18.0, true);
        let state = label("", rect(90.0, HIGH - 72.0, 290.0, 18.0), 13.0, false);
        state.setTextColor(Some(&NSColor::secondaryLabelColor()));

        let row = |number: f64| HIGH - 136.0 - number * 40.0;
        let button = |title: &str, action: Sel, x: f64, wide: f64| {
            // SAFETY: the target has the action, and is kept below.
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(title),
                    Some(&target),
                    Some(action),
                    mtm,
                )
            };
            button.setFrame(rect(x, 18.0, wide, 32.0));
            view.addSubview(&button);
            button
        };
        let switch = |text: &str, number: f64, action: Sel| {
            label(text, rect(SIDE, row(number), 220.0, 20.0), 13.0, false);
            let switch = NSSwitch::new(mtm);
            // SAFETY: as above.
            unsafe {
                switch.setTarget(Some(&target));
                switch.setAction(Some(action));
            }
            switch.setFrame(rect(WIDE - SIDE - 42.0, row(number) - 3.0, 42.0, 26.0));
            view.addSubview(&switch);
            switch
        };
        let choice = |text: &str, number: f64| {
            label(text, rect(SIDE, row(number), 120.0, 20.0), 13.0, false);
            let choice = NSPopUpButton::initWithFrame_pullsDown(
                NSPopUpButton::alloc(mtm),
                rect(WIDE - SIDE - 210.0, row(number) - 4.0, 213.0, 28.0),
                false,
            );
            choice.setAutoenablesItems(false);
            view.addSubview(&choice);
            choice
        };
        let on = switch("On", 0.0, sel!(turn:));
        let shortcut = choice("Hold to speak", 1.0);
        let microphone = choice("Microphone", 2.0);
        let start = switch("Start with the computer", 3.0, sel!(start:));
        let copy = button("Copy last words", sel!(copyLast:), SIDE - 6.0, 140.0);
        let allow = button("Allow…", sel!(allowNext:), 168.0, 88.0);
        button("Quit Bolo", sel!(quit:), WIDE - SIDE - 104.0, 110.0);
        window.center();
        Self {
            window,
            state,
            allow,
            on,
            shortcut,
            microphone,
            start,
            copy,
            target,
        }
    }

    pub fn open(&self, app: &App) {
        self.fill(app);
        #[allow(deprecated)]
        NSApplication::sharedApplication(self.window.mtm()).activateIgnoringOtherApps(true);
        self.window.makeKeyAndOrderFront(None);
    }

    /// Show how things are now, when it is open.
    pub fn refresh(&self, app: &App) {
        if self.window.isVisible() {
            self.fill(app);
        }
    }

    pub fn fill(&self, app: &App) {
        let settings = &app.settings;
        let keys = shortcut_name(&settings.shortcut);
        let missing = menu::missing();
        let state = match missing {
            Some((what, _)) => what.to_owned(),
            None if !settings.on => "Off. It does not listen.".into(),
            None => format!("Hold {keys} and speak Bangla."),
        };
        self.state.setStringValue(&NSString::from_str(&state));
        self.allow.setHidden(missing.is_none());
        let value = |on: bool| {
            if on {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            }
        };
        self.on.setState(value(settings.on));
        self.start.setState(value(menu::starts_with_computer()));
        self.copy.setEnabled(!app.last.is_empty());
        let shortcuts = SHORTCUTS.map(|(id, title)| (title.to_owned(), id.to_owned()));
        self.choices(&self.shortcut, &shortcuts, keys, sel!(shortcut:));
        let mut microphones = vec![("The computer's choice".to_owned(), String::new())];
        microphones.extend(mic::all());
        let chosen = microphones
            .iter()
            .find(|(_, id)| *id == settings.microphone);
        let chosen = chosen.unwrap_or(&microphones[0]).0.clone();
        self.choices(&self.microphone, &microphones, &chosen, sel!(microphone:));
    }

    fn choices(&self, list: &NSPopUpButton, all: &[(String, String)], chosen: &str, action: Sel) {
        let mtm = self.window.mtm();
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        let mut place = 0;
        for (i, (title, id)) in all.iter().enumerate() {
            let item = NSMenuItem::new(mtm);
            item.setTitle(&NSString::from_str(title));
            // SAFETY: the target has the action and is kept with the window.
            unsafe {
                item.setTarget(Some(&self.target));
                item.setAction(Some(action));
                item.setRepresentedObject(Some(&NSString::from_str(id)));
            }
            menu.addItem(&item);
            if title == chosen {
                place = i as isize;
            }
        }
        list.setMenu(Some(&menu));
        list.selectItemAtIndex(place);
    }

    /// A picture of it, to look at while building.
    #[cfg(debug_assertions)]
    pub fn view(&self) -> Retained<NSView> {
        self.window.contentView().expect("it was given one")
    }
}
