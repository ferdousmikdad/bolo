//! Hears and writes down, on a thread of its own. The language is read when
//! the user first speaks and leaves the memory after some minutes of quiet.

use std::{
    sync::{
        Arc, Mutex, MutexGuard,
        mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel},
    },
    thread,
    time::{Duration, Instant},
};

use crate::{
    engine::{Listen, Voice, Which},
    languages::{Language, find},
    mic,
    shelf::Shelf,
    sixteen::Sixteen,
};

/// The language leaves the memory after this long with no speaking.
const IDLE: Duration = Duration::from_secs(300);
/// The end of the last word often comes after the key was let go.
const TAIL: Duration = Duration::from_millis(250);
/// A microphone that gives nothing for this long is not there.
const DEAF: Duration = Duration::from_secs(3);
const LONGEST: Duration = Duration::from_secs(600);
const TURN: Duration = Duration::from_millis(30);
/// So many seconds of speech tell which language it is.
const TELLS: f32 = 2.0;

pub enum Job {
    /// Open this microphone and hear this language, or any.
    Begin {
        number: u64,
        microphone: String,
        language: String,
    },
    End,
    Cancel,
    /// Write down what waited for its language to come.
    Waited {
        number: u64,
        language: &'static Language,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub words: String,
    /// Its code.
    pub language: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    Said(Said),
    Nothing,
    /// The sound waits until this language is here.
    Missing(&'static Language),
    Failed(String),
}

/// What of one time of speaking is known.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    /// Which time it is.
    pub number: u64,
    /// All the words, the newest may still change.
    pub words: String,
    /// Those that can be written into other programs. It only grows.
    pub steady: String,
    /// How loud it is now, 0 to 1.
    pub level: f32,
    pub done: Option<Done>,
}

#[derive(Clone, Default)]
pub struct Now(Arc<Mutex<Heard>>);

impl Now {
    fn lock(&self) -> MutexGuard<'_, Heard> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self) -> Heard {
        self.lock().clone()
    }

    #[cfg(test)]
    pub fn set(&self, heard: Heard) {
        *self.lock() = heard;
    }

    fn begin(&self, number: u64) {
        *self.lock() = Heard {
            number,
            ..Heard::default()
        };
    }

    fn done(&self, done: Result<Done, String>) {
        let mut heard = self.lock();
        heard.level = 0.0;
        heard.done = Some(done.unwrap_or_else(Done::Failed));
    }
}

pub fn start(shelf: Shelf) -> (Sender<Job>, Now) {
    let (jobs, todo) = channel();
    let now = Now::default();
    let ours = now.clone();
    thread::spawn(move || run(Voice::new(shelf), &todo, &ours));
    (jobs, now)
}

fn run(mut voice: Voice, todo: &Receiver<Job>, now: &Now) {
    // Sound of a language that is not here yet.
    let mut waits = Vec::new();
    loop {
        match todo.recv_timeout(IDLE) {
            Err(RecvTimeoutError::Timeout) => voice.forget(),
            Err(RecvTimeoutError::Disconnected) => return,
            Ok(Job::Begin {
                number,
                microphone,
                language,
            }) => {
                now.begin(number);
                waits.clear();
                let done = hear(&mut voice, &microphone, &language, todo, now, &mut waits);
                now.done(done);
            }
            Ok(Job::Waited { number, language }) => {
                now.begin(number);
                let words = voice.whole(language, &waits);
                now.done(words.map(|words| said(words, language)));
            }
            Ok(Job::End | Job::Cancel) => {}
        }
    }
}

fn said(words: String, language: &Language) -> Done {
    if words.is_empty() {
        return Done::Nothing;
    }
    Done::Said(Said {
        words,
        language: language.code,
    })
}

enum Piece {
    Sound(Vec<f32>),
    /// The last piece.
    End(Vec<f32>),
    Cancel,
}

/// The open microphone, until the user is done.
struct Ear<'a> {
    open: Option<mic::Open>,
    sixteen: Sixteen,
    todo: &'a Receiver<Job>,
    now: &'a Now,
    start: Instant,
    last: Instant,
    ends: Option<Instant>,
    any: bool,
}

impl<'a> Ear<'a> {
    fn new(microphone: &str, todo: &'a Receiver<Job>, now: &'a Now) -> Result<Self, String> {
        let open = mic::open(microphone)?;
        Ok(Self {
            sixteen: Sixteen::new(open.rate),
            open: Some(open),
            todo,
            now,
            start: Instant::now(),
            last: Instant::now(),
            ends: None,
            any: false,
        })
    }

    fn next(&mut self) -> Piece {
        loop {
            match self.todo.try_recv() {
                Ok(Job::End) => self.ends = Some(Instant::now() + TAIL),
                Ok(Job::Cancel) | Err(TryRecvError::Disconnected) => return Piece::Cancel,
                _ => {}
            }
            if self.start.elapsed() > LONGEST && self.ends.is_none() {
                self.ends = Some(Instant::now());
            }
            let Some(open) = &self.open else {
                return Piece::End(Vec::new());
            };
            let mut end = false;
            let mut sound = Vec::new();
            match open.sound.recv_timeout(TURN) {
                Ok(first) => {
                    // What waited comes in one go.
                    sound = first;
                    self.last = Instant::now();
                }
                // Its end, as when it is pulled out: keep what was said.
                Err(RecvTimeoutError::Disconnected) => end = true,
                Err(RecvTimeoutError::Timeout) => end = self.last.elapsed() > DEAF,
            }
            sound.extend(open.sound.try_iter().flatten());
            end |= self.ends.is_some_and(|end| Instant::now() >= end);
            if sound.is_empty() && !end {
                continue;
            }
            self.any |= sound.iter().any(|one| *one != 0.0);
            self.now.lock().level = loud(&sound);
            let sound = self.sixteen.take(&sound);
            if end {
                // The microphone closes now, not when the words are ready.
                self.open = None;
                return Piece::End(sound);
            }
            return Piece::Sound(sound);
        }
    }

    /// Whether there was only nothing: macOS and Windows give that when the
    /// microphone is not allowed.
    fn deaf(&self) -> bool {
        !self.any && self.start.elapsed() > Duration::from_millis(700)
    }
}

/// From opening the microphone to the last word.
fn hear(
    voice: &mut Voice,
    microphone: &str,
    code: &str,
    todo: &Receiver<Job>,
    now: &Now,
    waits: &mut Vec<f32>,
) -> Result<Done, String> {
    // First the microphone: what is said while the language is read waits.
    let mut ear = Ear::new(microphone, todo, now)?;
    let (mut sound, mut end) = (Vec::new(), false);
    let language = match find(code) {
        Some(one) => one,
        // Listen until it is clear which one it is.
        None => loop {
            let new = match ear.next() {
                Piece::Cancel => return Ok(Done::Nothing),
                Piece::Sound(new) => new,
                Piece::End(new) => {
                    end = true;
                    new
                }
            };
            let half = |count: usize| count / 8000;
            let look = half(sound.len()) != half(sound.len() + new.len());
            sound.extend(new);
            if !end && !(look && voice.speech(&sound)? >= TELLS) {
                continue;
            }
            match voice.which(&sound)? {
                Which::Here(one) => break one,
                Which::None if !end => {}
                Which::None if ear.deaf() => return Err(crate::system::NO_SOUND.into()),
                Which::None => return Ok(Done::Nothing),
                // The rest of it is to be written later too.
                Which::Missing(one) => {
                    while !end {
                        match ear.next() {
                            Piece::Cancel => return Ok(Done::Nothing),
                            Piece::Sound(new) => sound.extend(new),
                            Piece::End(new) => {
                                sound.extend(new);
                                end = true;
                            }
                        }
                    }
                    *waits = sound;
                    return Ok(Done::Missing(one));
                }
            }
        },
    };
    let mut listen = Listen::new(voice.models(language)?, language)?;
    listen.hear(&sound);
    while !end {
        match ear.next() {
            Piece::Cancel => return Ok(Done::Nothing),
            Piece::Sound(new) => listen.hear(&new),
            Piece::End(new) => {
                listen.hear(&new);
                end = true;
            }
        }
        show(now, &listen);
    }
    if ear.deaf() {
        return Err(crate::system::NO_SOUND.into());
    }
    listen.end();
    show(now, &listen);
    Ok(said(listen.words(), language))
}

fn show(now: &Now, listen: &Listen) {
    let mut heard = now.lock();
    heard.words = listen.words();
    heard.steady = listen.steady().to_owned();
}

/// How loud speech is, with quiet speech still well above nothing.
fn loud(sound: &[f32]) -> f32 {
    let power = sound.iter().map(|one| one * one).sum::<f32>() / sound.len().max(1) as f32;
    let decibel = 10.0 * power.max(1e-9).log10();
    ((decibel + 55.0) / 40.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loud_goes_from_nothing_to_one() {
        assert_eq!(loud(&[]), 0.0);
        assert_eq!(loud(&[0.0; 100]), 0.0);
        let quiet = loud(&[0.01; 100]);
        assert!(quiet > 0.2 && quiet < 0.6, "{quiet}");
        assert_eq!(loud(&[1.0; 100]), 1.0);
    }
}
