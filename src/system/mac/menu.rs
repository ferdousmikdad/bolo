//! The icon in the menu bar and its menu, made new each time it opens.

use std::{fs, path::PathBuf, process::Command};

use block2::RcBlock;
use objc2::{
    MainThreadMarker, MainThreadOnly, class, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSControlStateValueOff, NSControlStateValueOn, NSImage, NSMenu, NSMenuDelegate,
    NSMenuItem, NSPasteboard, NSPasteboardTypeString, NSStatusBar, NSStatusItem,
};
use objc2_foundation::{NSBundle, NSSize, NSString, ns_string};

use super::{Mac, SHORTCUTS, home, shortcut_name, with, write};
use crate::mic;

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "BoloMenu"]
    struct Target;

    // SAFETY: nothing to keep to.
    unsafe impl NSObjectProtocol for Target {}

    // SAFETY: the method has the arguments the protocol gives.
    unsafe impl NSMenuDelegate for Target {
        #[unsafe(method(menuNeedsUpdate:))]
        fn update(&self, menu: &NSMenu) {
            with(|mac| fill(mac, menu, self));
        }
    }

    impl Target {
        #[unsafe(method(turn:))]
        fn turn(&self, _: &NSMenuItem) {
            with(|mac| {
                mac.app.settings.on = !mac.app.settings.on;
                mac.save();
                mac.menu.look(mac.app.settings.on);
            });
        }

        #[unsafe(method(shortcut:))]
        fn shortcut(&self, item: &NSMenuItem) {
            let name = word(item);
            with(|mac| {
                mac.app.settings.shortcut = name;
                mac.save();
            });
        }

        #[unsafe(method(microphone:))]
        fn microphone(&self, item: &NSMenuItem) {
            let name = word(item);
            with(|mac| {
                mac.app.settings.microphone = name;
                mac.save();
            });
        }

        #[unsafe(method(copyLast:))]
        fn copy_last(&self, _: &NSMenuItem) {
            with(|mac| {
                let board = NSPasteboard::generalPasteboard();
                board.clearContents();
                // SAFETY: a name macOS gives.
                let kind = unsafe { NSPasteboardTypeString };
                board.setString_forType(&NSString::from_str(&mac.app.last), kind);
            });
        }

        #[unsafe(method(start:))]
        fn start(&self, _: &NSMenuItem) {
            start_with_computer(!starts_with_computer());
        }

        #[unsafe(method(allow:))]
        fn allow(&self, item: &NSMenuItem) {
            let page = word(item);
            if page == "Privacy_Accessibility" {
                write::ask();
            }
            let _ = Command::new("/usr/bin/open")
                .arg(format!("x-apple.systempreferences:com.apple.preference.security?{page}"))
                .status();
        }

        #[unsafe(method(quit:))]
        fn quit(&self, _: &NSMenuItem) {
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }
    }
);

/// What the item stands for.
fn word(item: &NSMenuItem) -> String {
    item.representedObject()
        .and_then(|object| object.downcast::<NSString>().ok())
        .map(|text| text.to_string())
        .unwrap_or_default()
}

pub struct Menu {
    item: Retained<NSStatusItem>,
    /// The menu asks it, and macOS does not keep it.
    _target: Retained<Target>,
    pictures: [Option<Retained<NSImage>>; 2],
    hears: bool,
}

impl Menu {
    pub fn new(mtm: MainThreadMarker) -> Self {
        // SAFETY: the usual way to make an object.
        let target: Retained<Target> =
            unsafe { msg_send![super(Target::alloc(mtm).set_ivars(())), init] };
        // -1: as wide as the picture.
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(-1.0);
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        menu.setDelegate(Some(ProtocolObject::from_ref(&*target)));
        item.setMenu(Some(&menu));
        let pictures = ["menu", "menu-on"].map(|name| {
            let picture = NSImage::imageNamed(&NSString::from_str(name))?;
            picture.setSize(NSSize::new(18.0, 18.0));
            // Black or white, as the menu bar needs.
            picture.setTemplate(true);
            Some(picture)
        });
        let this = Self {
            item,
            _target: target,
            pictures,
            hears: false,
        };
        this.draw(mtm);
        this
    }

    fn draw(&self, mtm: MainThreadMarker) {
        let Some(button) = self.item.button(mtm) else {
            return;
        };
        match &self.pictures[usize::from(self.hears)] {
            Some(picture) => button.setImage(Some(picture)),
            None => button.setTitle(ns_string!("বলো")),
        }
        button.setToolTip(Some(ns_string!("Bolo")));
    }

    pub fn hears(&mut self, hears: bool) {
        if self.hears != hears {
            self.hears = hears;
            self.draw(self._target.mtm());
        }
    }

    /// Pale while it is off.
    fn look(&self, on: bool) {
        if let Some(button) = self.item.button(self._target.mtm()) {
            button.setAppearsDisabled(!on);
        }
    }
}

fn fill(mac: &mut Mac, menu: &NSMenu, target: &Target) {
    let mtm = target.mtm();
    let object: &AnyObject = target;
    let add = |menu: &NSMenu, title: &str, action: Option<Sel>, word: &str, on: bool| {
        let item = NSMenuItem::new(mtm);
        item.setTitle(&NSString::from_str(title));
        // SAFETY: the target has each action used below, and lives on.
        unsafe {
            item.setAction(action);
            item.setTarget(Some(object));
            item.setRepresentedObject(Some(&NSString::from_str(word)));
        }
        item.setEnabled(action.is_some());
        item.setState(if on {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        menu.addItem(&item);
        item
    };
    let line = |menu: &NSMenu| menu.addItem(&NSMenuItem::separatorItem(mtm));
    let settings = &mac.app.settings;
    menu.removeAllItems();
    let keys = shortcut_name(&settings.shortcut);
    add(menu, &format!("Hold {keys} and speak"), None, "", false);
    line(menu);
    let mut missing = false;
    for (title, page, lacks) in [
        (
            "Allow writing (Accessibility)…",
            "Privacy_Accessibility",
            !write::allowed(),
        ),
        (
            "Allow the microphone…",
            "Privacy_Microphone",
            microphone_refused(),
        ),
    ] {
        if lacks {
            missing = true;
            add(menu, title, Some(sel!(allow:)), page, false);
        }
    }
    if missing {
        line(menu);
    }
    add(menu, "On", Some(sel!(turn:)), "", settings.on);
    let more = add(menu, "Shortcut", Some(sel!(shortcut:)), "", false);
    let list = NSMenu::new(mtm);
    list.setAutoenablesItems(false);
    for (name, title) in SHORTCUTS {
        add(&list, title, Some(sel!(shortcut:)), name, title == keys);
    }
    more.setSubmenu(Some(&list));
    let more = add(menu, "Microphone", Some(sel!(microphone:)), "", false);
    let list = NSMenu::new(mtm);
    list.setAutoenablesItems(false);
    let all = mic::all();
    let known = all.iter().any(|(_, id)| *id == settings.microphone);
    add(
        &list,
        "The computer's choice",
        Some(sel!(microphone:)),
        "",
        !known,
    );
    for (name, id) in &all {
        add(
            &list,
            name,
            Some(sel!(microphone:)),
            id,
            *id == settings.microphone,
        );
    }
    more.setSubmenu(Some(&list));
    let copy = (!mac.app.last.is_empty()).then_some(sel!(copyLast:));
    add(menu, "Copy last words", copy, "", false);
    let starts = starts_with_computer();
    add(
        menu,
        "Start with the computer",
        Some(sel!(start:)),
        "",
        starts,
    );
    line(menu);
    add(menu, "Quit Bolo", Some(sel!(quit:)), "", false);
}

const AGENT: &str = "com.ferdousmikdad.bolo.start";

fn agent() -> PathBuf {
    home().join(format!("Library/LaunchAgents/{AGENT}.plist"))
}

fn bundle() -> String {
    NSBundle::mainBundle().bundlePath().to_string()
}

/// In its lasting place, not on the disk image or where it was built.
pub fn installed() -> bool {
    let path = bundle();
    path.ends_with(".app")
        && (path.starts_with("/Applications/")
            || path.starts_with(&*home().join("Applications").to_string_lossy()))
}

pub fn starts_with_computer() -> bool {
    agent().is_file()
}

pub fn start_with_computer(on: bool) {
    let file = agent();
    if !on {
        let _ = fs::remove_file(file);
        return;
    }
    if let Some(folder) = file.parent() {
        let _ = fs::create_dir_all(folder);
    }
    let path = bundle().replace('&', "&amp;").replace('<', "&lt;");
    let _ = fs::write(
        file,
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>{AGENT}</string>
<key>ProgramArguments</key><array><string>/usr/bin/open</string><string>{path}</string></array>
<key>RunAtLoad</key><true/>
</dict></plist>
"#
        ),
    );
}

/// 0 not asked yet, 1 or 2 refused, 3 allowed.
fn microphone() -> isize {
    // SAFETY: the class and its method are there since macOS 10.14; "soun"
    // is macOS's own name for sound.
    unsafe {
        msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: ns_string!("soun")]
    }
}

pub fn microphone_refused() -> bool {
    matches!(microphone(), 1 | 2)
}

pub fn ask_microphone() {
    if microphone() == 0 {
        let block = RcBlock::new(|_: Bool| {});
        // SAFETY: as above; macOS keeps its own copy of the block.
        unsafe {
            let _: () = msg_send![
                class!(AVCaptureDevice),
                requestAccessForMediaType: ns_string!("soun"),
                completionHandler: &*block
            ];
        }
    }
}
