//! Bolo: speak, and it is written, in its window or where the cursor is.
//! Everything happens on this computer; only the languages come from the
//! internet, once each, and once a day the number of the newest Bolo.

#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod app;
mod engine;
mod languages;
mod mic;
mod mixed;
mod newer;
mod page;
mod settings;
mod shelf;
mod shortcut;
mod sixteen;
mod steady;
mod store;
mod system;
mod wav;
mod worker;

use std::path::Path;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        // To check languages without a microphone: `bn`, or `en+bn`.
        ["--file", sound, codes] => match from_file(Path::new(sound), codes) {
            Ok(words) => println!("{words}"),
            Err(why) => eprintln!("{why}"),
        },
        #[cfg(all(debug_assertions, target_os = "macos"))]
        ["--try-writing"] => system::try_out::run(),
        _ => system::run(),
    }
}

fn from_file(sound: &Path, codes: &str) -> Result<String, String> {
    let (sound, rate) = wav::read(sound)?;
    let shelf = shelf::Shelf::new(system::places().languages);
    let find = |code| languages::find(code).ok_or(format!("I do not know {code}."));
    let all = codes.split('+').map(find).collect::<Result<Vec<_>, _>>()?;
    let look = (all.len() > 1).then_some(languages::AUTO);
    let codes = all.iter().map(|one| one.code).chain(look);
    for file in codes.flat_map(languages::needs) {
        if !shelf.has(file) {
            shelf.bring(file)?;
        }
    }
    let sound = sixteen::Sixteen::new(rate).take(&sound);
    match worker::written(&engine::Voice::new(shelf), &sound, &all)? {
        worker::Done::Said(said) => Ok(said.words),
        _ => Ok(String::new()),
    }
}
