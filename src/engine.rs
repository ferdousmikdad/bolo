//! Speech to words with tinyasr. All of it on this computer.

use tinyasr::{Event, Models, Options, Session, Transcription, Word, lid};

use crate::{
    languages::{ALL, File, Language, QUIET, WHICH, find},
    shelf::Shelf,
    steady::Steady,
};

const BROKEN: &str = "The language cannot be read. Remove it in the list and get it again.";
/// Surer than this that it is a language that is not here.
const SURE: f32 = 0.5;

/// What is in memory.
pub struct Voice {
    shelf: Shelf,
    models: Option<(&'static File, Models)>,
    which: Option<lid::Model>,
}

/// The language of a piece of sound.
#[derive(Debug, PartialEq)]
pub enum Which {
    Here(&'static Language),
    /// It sounds like this one, which did not come down yet.
    Missing(&'static Language),
    /// Nobody speaks.
    None,
}

impl Voice {
    pub fn new(shelf: Shelf) -> Self {
        Self {
            shelf,
            models: None,
            which: None,
        }
    }

    pub fn forget(&mut self) {
        self.models = None;
        self.which = None;
    }

    /// Reads the language into memory, when it is not there: a fifth of a
    /// second.
    pub fn models(&mut self, language: &Language) -> Result<&Models, String> {
        let file = language.file();
        if self.models.as_ref().is_none_or(|(old, _)| *old != file) {
            self.models = None;
            let (asr, quiet) = (self.shelf.path(file), self.shelf.path(&QUIET));
            let mut models = Models::load_file(asr, quiet).map_err(|_| BROKEN)?;
            models.set_threads(threads());
            self.models = Some((file, models));
        }
        Ok(&self.models.as_ref().ok_or(BROKEN)?.1)
    }

    fn detector(&mut self) -> Result<&lid::Model, String> {
        if self.which.is_none() {
            let read = |file| std::fs::read(self.shelf.path(file)).map_err(|_| BROKEN);
            let mut which = lid::Model::from_bytes(&read(&WHICH)?).map_err(|_| BROKEN)?;
            which.set_vad(&read(&QUIET)?).map_err(|_| BROKEN)?;
            which.set_threads(threads());
            self.which = Some(which);
        }
        Ok(self.which.as_ref().ok_or(BROKEN)?)
    }

    /// Seconds of speech in this sound, without the quiet.
    pub fn speech(&mut self, sound: &[f32]) -> Result<f32, String> {
        let ranges = self.detector()?.speech_ranges(sound).unwrap_or_default();
        let count: usize = ranges.iter().map(|(from, to)| to - from).sum();
        Ok(count as f32 / 16_000.0)
    }

    pub fn which(&mut self, sound: &[f32]) -> Result<Which, String> {
        let here: Vec<&str> = ALL
            .iter()
            .filter(|one| self.shelf.has(one.file()))
            .map(|one| one.code)
            .collect();
        let all: Vec<&str> = ALL.iter().map(|one| one.code).collect();
        let detector = self.detector()?;
        let Some((code, sure)) = detector.detect(sound, &all) else {
            return Ok(Which::None);
        };
        let found = find(&code).ok_or(BROKEN)?;
        if here.contains(&found.code) {
            return Ok(Which::Here(found));
        }
        // Not sure: then it is rather one of those the user has.
        if sure < SURE
            && !here.is_empty()
            && let Some((code, _)) = detector.detect(sound, &here)
        {
            return Ok(Which::Here(find(&code).ok_or(BROKEN)?));
        }
        Ok(Which::Missing(found))
    }

    /// All the words of a sound that ended.
    pub fn whole(&mut self, language: &Language, sound: &[f32]) -> Result<String, String> {
        let models = self.models(language)?;
        let mut all = Transcription::new(models, language.code, 0)?;
        all.push(sound);
        all.finish();
        let words: String = all.flatten().map(|word| written(&word)).collect();
        Ok(words.trim().to_owned())
    }
}

/// More than the fast cores make it slower.
fn threads() -> usize {
    let all = std::thread::available_parallelism().map_or(2, usize::from);
    (all / 2).clamp(1, 4)
}

/// With its space before it, where there is one.
fn written(word: &Word) -> String {
    if word.join {
        word.text.clone()
    } else {
        format!(" {}", word.text)
    }
}

fn all(words: &[Word]) -> Vec<String> {
    words.iter().map(written).collect()
}

/// One time of speaking.
pub struct Listen<'a> {
    session: Session<'a>,
    steady: Steady,
    /// The sentences that ended.
    sure: String,
    /// The words that may still change.
    open: String,
}

impl<'a> Listen<'a> {
    pub fn new(models: &'a Models, language: &Language) -> Result<Self, String> {
        Ok(Self {
            session: Session::new(models, language.code, Options::default())?,
            steady: Steady::default(),
            sure: String::new(),
            open: String::new(),
        })
    }

    /// One channel, 16,000 a second.
    pub fn hear(&mut self, sound: &[f32]) {
        let events = self.session.push(sound);
        self.take(events);
    }

    pub fn end(&mut self) {
        let events = self.session.finish();
        self.take(events);
        self.open.clear();
    }

    fn take(&mut self, events: Vec<Event>) {
        for event in events {
            match event {
                Event::Commit(words) => {
                    let words = all(&words);
                    self.steady.sure(&words);
                    self.sure.extend(words);
                    self.open.clear();
                }
                Event::Partial { open, tail } => {
                    let open = all(&open);
                    self.open = open.concat() + &all(&tail).concat();
                    self.steady.open(open);
                }
                _ => {}
            }
        }
    }

    /// As good as it is known now.
    pub fn words(&self) -> String {
        format!("{}{}", self.sure, self.open).trim().to_owned()
    }

    /// What can be written already. It only grows.
    pub fn steady(&self) -> &str {
        self.steady.out.trim_start()
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::{languages::needs, sixteen::Sixteen, wav};

    fn root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
    }

    fn sound(file: &str) -> Vec<f32> {
        let (sound, rate) = wav::read(&root().join("tests/sound").join(file)).unwrap();
        Sixteen::new(rate).take(&sound)
    }

    /// The first time it takes them from the internet.
    fn voice(folder: PathBuf, codes: &[&str]) -> Voice {
        let shelf = Shelf::new(folder);
        for file in codes.iter().flat_map(|code| needs(code)) {
            if !shelf.has(file) {
                shelf.bring(file).unwrap();
            }
        }
        Voice::new(shelf)
    }

    #[test]
    fn it_hears_while_one_speaks_and_after() {
        let mut voice = voice(root().join("target/languages"), &["bn", "en", "auto"]);
        for (file, code, has) in [
            ("0.wav", "bn", "ঘণ্টায় টুইট করছেন"),
            ("1.wav", "bn", "তোমার দেশের জন্য"),
            ("2.wav", "en", "what you can do for your country"),
        ] {
            let (sound, language) = (sound(file), find(code).unwrap());
            assert_eq!(voice.which(&sound), Ok(Which::Here(language)));
            let whole = voice.whole(language, &sound).unwrap();
            let mut listen = Listen::new(voice.models(language).unwrap(), language).unwrap();
            let mut before = String::new();
            for piece in sound.chunks(480) {
                listen.hear(piece);
                assert!(listen.steady().starts_with(&before));
                before = listen.steady().to_owned();
            }
            println!("steady: {before}");
            assert!(
                before.chars().count() > 20,
                "nothing was written while speaking"
            );
            listen.end();
            let words = listen.words();
            println!(
                "words:  {words}\nout:    {}\nwhole:  {whole}",
                listen.steady()
            );
            // The model may write য় in one sign or two.
            let plain = |text: &str| text.replace("\u{9af}\u{9bc}", "\u{9df}");
            assert!(plain(&words).contains(&plain(has)), "{words}");
            assert!(plain(&whole).contains(&plain(has)), "{whole}");
            assert!(listen.steady().starts_with(&before));
            let count = |text: &str| text.split(' ').count();
            assert!(count(listen.steady()).abs_diff(count(&words)) <= 1);
        }
        assert_eq!(voice.which(&[0.0; 32_000]), Ok(Which::None));
    }

    #[test]
    fn a_language_that_is_not_here_is_named() {
        let mut voice = voice(root().join("target/languages-auto"), &["auto"]);
        let bangla = find("bn").unwrap();
        assert_eq!(voice.which(&sound("1.wav")), Ok(Which::Missing(bangla)));
        assert!(voice.whole(bangla, &sound("1.wav")).is_err());
    }
}
