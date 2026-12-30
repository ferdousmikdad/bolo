//! What happens when, the same on every system: hold the key, speak, let go,
//! and the words are written.

use std::{sync::mpsc::Sender, time::Duration};

use crate::{
    settings::Settings,
    worker::{Heard, Job, Now},
};

/// Held this long, alone, before the microphone opens: a shortcut that begins
/// with the same keys does not open it.
const HOLD: Duration = Duration::from_millis(220);
/// How long a note stays.
const NOTE: Duration = Duration::from_secs(4);
/// The words are ready long before this.
const LATE: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Quiet,
    /// The key went down.
    Down(Duration),
    /// The key is held and the microphone open.
    Hearing,
    /// Let go: the last words come.
    Ending(Duration),
    /// Another key came: wait until everything is let go.
    Spoiled,
}

/// What the bubble shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub words: String,
    /// The bars beside the words, while it hears.
    pub level: Option<f32>,
}

/// What the system has to do now.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// Write this where the cursor is.
    Write(String),
    /// Remember which window is in front: the words belong there.
    Here,
}

pub struct App {
    pub settings: Settings,
    stage: Stage,
    jobs: Sender<Job>,
    now: Now,
    count: u64,
    note: Option<(String, Duration)>,
    /// The last words, until Bolo ends. Never in a file.
    pub last: String,
}

impl App {
    pub fn new(settings: Settings, jobs: Sender<Job>, now: Now) -> Self {
        Self {
            settings,
            stage: Stage::Quiet,
            jobs,
            now,
            count: 0,
            note: None,
            last: String::new(),
        }
    }

    pub fn note(&mut self, words: &str, now: Duration) {
        self.note = Some((words.into(), now + NOTE));
    }

    /// Whether the keys of the shortcut are down, and nothing else with them.
    pub fn keys(&mut self, down: bool, now: Duration) -> Option<Do> {
        match (self.stage, down) {
            (Stage::Quiet, true) if self.settings.on => self.stage = Stage::Down(now),
            (Stage::Down(_) | Stage::Spoiled, false) => self.stage = Stage::Quiet,
            (Stage::Hearing, false) => {
                self.stage = Stage::Ending(now);
                let _ = self.jobs.send(Job::End);
                return Some(Do::Here);
            }
            _ => {}
        }
        None
    }

    /// Another key: it was a shortcut, or the user wants to stop.
    pub fn other_key(&mut self) {
        match self.stage {
            Stage::Down(_) => self.stage = Stage::Spoiled,
            Stage::Hearing => {
                let _ = self.jobs.send(Job::Cancel);
                self.stage = Stage::Spoiled;
            }
            _ => {}
        }
    }

    /// Whether it has to be called again soon.
    pub fn busy(&self) -> bool {
        self.stage != Stage::Quiet || self.note.is_some()
    }

    /// Some times a second while it is busy. `ready`: why it may not hear
    /// now, asked only when it would begin.
    pub fn tick(
        &mut self,
        now: Duration,
        ready: impl FnOnce() -> Result<(), String>,
    ) -> Option<Do> {
        if self.note.as_ref().is_some_and(|(_, until)| now >= *until) {
            self.note = None;
        }
        match self.stage {
            Stage::Down(since) if now.saturating_sub(since) >= HOLD => {
                if let Err(why) = ready() {
                    self.note(&why, now);
                    self.stage = Stage::Spoiled;
                    return None;
                }
                self.note = None;
                self.count += 1;
                self.stage = Stage::Hearing;
                let microphone = self.settings.microphone.clone();
                let _ = self.jobs.send(Job::Begin(self.count, microphone));
            }
            Stage::Hearing => {
                // A microphone that failed, or the longest time.
                if let Some(done) = self.heard().done {
                    self.stage = Stage::Spoiled;
                    return self.finish(done, now).into_iter().next();
                }
            }
            Stage::Ending(since) => {
                if let Some(done) = self.heard().done {
                    self.stage = Stage::Quiet;
                    return self.finish(done, now);
                }
                if now.saturating_sub(since) > LATE {
                    self.stage = Stage::Quiet;
                    self.note("That took too long. Try again.", now);
                }
            }
            _ => {}
        }
        None
    }

    fn heard(&self) -> Heard {
        let heard = self.now.get();
        if heard.number == self.count {
            heard
        } else {
            Heard::default()
        }
    }

    fn finish(&mut self, done: Result<String, String>, now: Duration) -> Option<Do> {
        match done {
            Ok(words) if words.is_empty() => {
                self.note("I heard no words.", now);
                None
            }
            Ok(words) => {
                self.last.clone_from(&words);
                // A space, so the next words do not stick to these.
                Some(Do::Write(words + " "))
            }
            Err(why) => {
                self.note(&why, now);
                None
            }
        }
    }

    pub fn shown(&self) -> Option<Shown> {
        const MOST: usize = 70;
        let hears = matches!(self.stage, Stage::Hearing | Stage::Ending(_));
        if hears {
            let heard = self.heard();
            let words = if heard.words.is_empty() {
                "Speak…".into()
            } else {
                end_of(&heard.words, MOST)
            };
            return Some(Shown {
                words,
                level: Some(heard.level),
            });
        }
        self.note.as_ref().map(|(words, _)| Shown {
            words: words.clone(),
            level: None,
        })
    }

    pub fn hears(&self) -> bool {
        self.stage == Stage::Hearing
    }
}

/// The last words of a long text, cut between two words.
fn end_of(words: &str, most: usize) -> String {
    let count = words.chars().count();
    if count <= most {
        return words.into();
    }
    let tail: String = words.chars().skip(count - most).collect();
    let whole = tail.split_once(' ').map_or(tail.as_str(), |(_, rest)| rest);
    format!("… {whole}")
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use super::*;

    const fn ms(time: u64) -> Duration {
        Duration::from_millis(time)
    }

    fn app() -> (App, Receiver<Job>, Now) {
        let (jobs, todo) = channel();
        let now = Now::default();
        (App::new(Settings::default(), jobs, now.clone()), todo, now)
    }

    fn fine() -> Result<(), String> {
        Ok(())
    }

    #[test]
    fn hold_speak_let_go_writes() {
        let (mut app, todo, now) = app();
        assert!(!app.busy());
        app.keys(true, ms(0));
        assert_eq!(app.tick(ms(100), fine), None);
        assert!(todo.try_recv().is_err() && app.shown().is_none());
        app.tick(ms(230), fine);
        assert!(matches!(todo.try_recv(), Ok(Job::Begin(1, _))));
        assert_eq!(app.shown().unwrap().words, "Speak…");
        now.set(Heard {
            number: 1,
            words: "আমি ভালো".into(),
            level: 0.5,
            done: None,
        });
        assert_eq!(app.shown().unwrap().words, "আমি ভালো");
        assert_eq!(app.keys(false, ms(900)), Some(Do::Here));
        assert!(matches!(todo.try_recv(), Ok(Job::End)));
        now.set(Heard {
            number: 1,
            done: Some(Ok("আমি ভালো আছি".into())),
            ..Heard::default()
        });
        let done = app.tick(ms(1200), fine);
        assert_eq!(done, Some(Do::Write("আমি ভালো আছি ".into())));
        assert_eq!(app.last, "আমি ভালো আছি");
        assert!(!app.busy() && app.shown().is_none());
        // The next time starts with nothing of the last.
        app.keys(true, ms(2000));
        app.tick(ms(2300), fine);
        assert_eq!(app.shown().unwrap().words, "Speak…");
        assert_eq!(app.tick(ms(2330), fine), None);
    }

    #[test]
    fn a_short_press_or_a_shortcut_opens_nothing() {
        let (mut app, todo, _) = app();
        app.keys(true, ms(0));
        app.keys(false, ms(150));
        app.tick(ms(400), fine);
        app.keys(true, ms(1000));
        app.other_key();
        app.tick(ms(2000), fine);
        // Still held: it does not begin again.
        app.keys(true, ms(2100));
        app.tick(ms(3000), fine);
        assert!(todo.try_recv().is_err() && app.shown().is_none());
        app.keys(false, ms(3100));
        assert!(!app.busy());
        app.settings.on = false;
        app.keys(true, ms(4000));
        app.tick(ms(5000), fine);
        assert!(todo.try_recv().is_err());
    }

    #[test]
    fn another_key_while_speaking_writes_nothing() {
        let (mut app, todo, now) = app();
        app.keys(true, ms(0));
        app.tick(ms(300), fine);
        app.other_key();
        assert!(matches!(todo.try_recv(), Ok(Job::Begin(..))));
        assert!(matches!(todo.try_recv(), Ok(Job::Cancel)));
        now.set(Heard {
            number: 1,
            done: Some(Ok("না".into())),
            ..Heard::default()
        });
        assert_eq!(app.tick(ms(400), fine), None);
        assert_eq!(app.keys(false, ms(500)), None);
        assert_eq!(app.tick(ms(600), fine), None);
    }

    #[test]
    fn what_is_wrong_is_said_and_goes_away() {
        let (mut app, todo, now) = app();
        app.keys(true, ms(0));
        app.tick(ms(300), || Err("Not in a password field.".into()));
        assert!(todo.try_recv().is_err());
        assert_eq!(app.shown().unwrap().words, "Not in a password field.");
        app.keys(false, ms(400));
        app.tick(ms(5000), fine);
        assert!(!app.busy());
        app.keys(true, ms(6000));
        app.tick(ms(6300), fine);
        now.set(Heard {
            number: 1,
            done: Some(Err("I found no microphone.".into())),
            ..Heard::default()
        });
        app.tick(ms(6400), fine);
        assert_eq!(app.shown().unwrap().words, "I found no microphone.");
        app.keys(false, ms(6500));
        app.tick(ms(12_000), fine);
        assert!(!app.busy());
    }

    #[test]
    fn a_long_text_shows_its_end() {
        assert_eq!(end_of("আমি ভালো", 70), "আমি ভালো");
        assert_eq!(end_of("one two three four", 10), "… four");
    }
}
