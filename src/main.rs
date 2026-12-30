//! Bolo: hold a key, speak Bangla, and it is written where the cursor is.
//! It is only an icon near the clock. Everything happens on this computer.

#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod app;
mod engine;
mod mic;
mod settings;
mod system;
mod wav;
mod worker;

use std::path::Path;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        // To check the model without a microphone.
        ["--file", sound] => match from_file(Path::new(sound)) {
            Ok(words) => println!("{words}"),
            Err(why) => eprintln!("{why}"),
        },
        ["--file", sound, "--out", out] => {
            let words = from_file(Path::new(sound)).unwrap_or_else(|why| why);
            let _ = std::fs::write(out, words);
        }
        #[cfg(all(debug_assertions, target_os = "macos"))]
        ["--pictures", folder] => system::pictures(Path::new(folder)),
        #[cfg(all(debug_assertions, target_os = "macos"))]
        ["--try-writing"] => system::try_out::run(),
        _ => system::run(),
    }
}

fn from_file(sound: &Path) -> Result<String, String> {
    let (sound, rate) = wav::read(sound)?;
    let places = system::places();
    let voice = engine::Voice::load(&places.libraries)?;
    let engine = voice.engine(&places.model)?;
    let mut listen = engine.listen();
    listen.hear(&sound, rate);
    Ok(listen.end(rate))
}
