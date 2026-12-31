//! Bolo: speak, and it is written, in its window or where the cursor is.
//! Everything happens on this computer; only the languages come from the
//! internet, once each.

#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod app;
mod engine;
mod languages;
mod mic;
mod page;
mod settings;
mod shelf;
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
        // To check a language without a microphone.
        ["--file", sound, code] => match from_file(Path::new(sound), code) {
            Ok(words) => println!("{words}"),
            Err(why) => eprintln!("{why}"),
        },
        #[cfg(all(debug_assertions, target_os = "macos"))]
        ["--try-writing"] => system::try_out::run(),
        _ => system::run(),
    }
}

fn from_file(sound: &Path, code: &str) -> Result<String, String> {
    let (sound, rate) = wav::read(sound)?;
    let shelf = shelf::Shelf::new(system::places().languages);
    for file in languages::needs(code) {
        if !shelf.has(file) {
            shelf.bring(file)?;
        }
    }
    let sound = sixteen::Sixteen::new(rate).take(&sound);
    let mut voice = engine::Voice::new(shelf);
    let language = match languages::find(code) {
        Some(one) => one,
        None => match voice.which(&sound)? {
            engine::Which::Here(one) => one,
            engine::Which::Missing(one) => return Err(format!("{} is not here.", one.name)),
            engine::Which::None => return Ok(String::new()),
        },
    };
    voice.whole(language, &sound)
}
