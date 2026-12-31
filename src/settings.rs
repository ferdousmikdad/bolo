//! A few choices in a small file.

use std::path::{Path, PathBuf};

use crate::languages::{AUTO, find};

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub on: bool,
    /// Which of the system's shortcuts, by its name there.
    pub shortcut: String,
    /// Empty: the computer's own choice.
    pub microphone: String,
    /// The language's code, or `auto`.
    pub language: String,
    /// `computer`, `light` or `dark`.
    pub look: String,
    /// It was started before.
    pub known: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            on: true,
            shortcut: String::new(),
            microphone: String::new(),
            language: "en".into(),
            look: "computer".into(),
            known: false,
        }
    }
}

impl Settings {
    pub fn read(file: &Path) -> Self {
        Self::from_text(&std::fs::read_to_string(file).unwrap_or_default())
    }

    fn from_text(text: &str) -> Self {
        let mut all = Self::default();
        for (name, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match name {
                "on" => all.on = value != "no",
                "shortcut" => all.shortcut = value.into(),
                "microphone" => all.microphone = value.into(),
                "language" if value == AUTO || find(value).is_some() => {
                    all.language = value.into();
                }
                "look" => all.look = value.into(),
                "known" => all.known = value == "yes",
                _ => {}
            }
        }
        all
    }

    fn text(&self) -> String {
        let yes = |on: bool| if on { "yes" } else { "no" };
        let line = |text: &str| text.replace(['\n', '\r'], " ");
        format!(
            "on={}\nshortcut={}\nmicrophone={}\nlanguage={}\nlook={}\nknown={}\n",
            yes(self.on),
            line(&self.shortcut),
            line(&self.microphone),
            line(&self.language),
            line(&self.look),
            yes(self.known)
        )
    }

    pub fn save(&self, file: &PathBuf) {
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(file, self.text());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_come_back() {
        let some = Settings {
            on: false,
            shortcut: "fn".into(),
            microphone: "a=b".into(),
            language: "no-Bokmål".into(),
            look: "dark".into(),
            known: true,
        };
        assert_eq!(Settings::from_text(&some.text()), some);
        assert_eq!(Settings::from_text("bad"), Settings::default());
        assert_eq!(Settings::from_text("language=xx").language, "en");
    }
}
