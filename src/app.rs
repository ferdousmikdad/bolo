//! What happens when, the same on every system: hold the key and speak, and
//! the words are written while they are said.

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

pub struct App {
    pub settings: Settings,
    stage: Stage,
    jobs: Sender<Job>,
    now: Now,
    count: u64,
    /// What of this time's words was given out to be written.
    written: String,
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
            written: String::new(),
            note: None,
            last: String::new(),
        }
    }

    pub fn note(&mut self, words: &str, now: Duration) {
        self.note = Some((words.into(), now + NOTE));
    }

    /// Whether the keys of the shortcut are down, and nothing else with them.
    pub fn keys(&mut self, down: bool, now: Duration) {
        match (self.stage, down) {
            (Stage::Quiet, true) if self.settings.on => self.stage = Stage::Down(now),
            (Stage::Down(_) | Stage::Spoiled, false) => self.stage = Stage::Quiet,
            (Stage::Hearing, false) => {
                self.stage = Stage::Ending(now);
                let _ = self.jobs.send(Job::End);
            }
            _ => {}
        }
    }

    /// Another key: it was a shortcut, or the user wants to stop.
    pub fn other_key(&mut self) {
        match self.stage {
            Stage::Down(_) => self.stage = Stage::Spoiled,
            Stage::Hearing => self.stop(),
            _ => {}
        }
    }

    /// Nothing more is written this time. What is there stays, and all that
    /// was heard can be copied.
    pub fn stop(&mut self) {
        let words = self.heard().words;
        if !words.is_empty() {
            self.last = words;
        }
        let _ = self.jobs.send(Job::Cancel);
        self.stage = Stage::Spoiled;
    }

    /// Whether it has to be called again soon.
    pub fn busy(&self) -> bool {
        self.stage != Stage::Quiet || self.note.is_some()
    }

    /// Some times a second while it is busy. `ready`: why it may not hear
    /// now, asked only when it would begin. Gives what is to be written now.
    pub fn tick(
        &mut self,
        now: Duration,
        ready: impl FnOnce() -> Result<(), String>,
    ) -> Option<String> {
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
                self.written.clear();
                self.stage = Stage::Hearing;
                let microphone = self.settings.microphone.clone();
                let _ = self.jobs.send(Job::Begin(self.count, microphone));
            }
            Stage::Hearing => {
                let heard = self.heard();
                // A microphone that failed, or the longest time.
                if let Some(done) = heard.done {
                    self.stage = Stage::Spoiled;
                    return self.finish(done, now);
                }
                return self.new_words(&heard.words);
            }
            Stage::Ending(since) => {
                let heard = self.heard();
                if let Some(done) = heard.done {
                    self.stage = Stage::Quiet;
                    return self.finish(done, now);
                }
                if now.saturating_sub(since) > LATE {
                    self.stage = Stage::Quiet;
                    self.note("That took too long. Try again.", now);
                    return None;
                }
                return self.new_words(&heard.words);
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

    /// What came to the words since the last time.
    fn new_words(&mut self, words: &str) -> Option<String> {
        let new = words.strip_prefix(&self.written)?.to_owned();
        self.written.push_str(&new);
        (!new.is_empty()).then_some(new)
    }

    fn finish(&mut self, done: Result<String, String>, now: Duration) -> Option<String> {
        match done {
            Ok(words) if words.is_empty() => {
                self.note("I heard no words.", now);
                None
            }
            Ok(words) => {
                let rest = self.new_words(&words).unwrap_or_default();
                self.last = words;
                // A space, so the next words do not stick to these.
                Some(rest + " ")
            }
            Err(why) => {
                self.note(&why, now);
                None
            }
        }
    }

    pub fn shown(&self) -> Option<Shown> {
        let hears = matches!(self.stage, Stage::Hearing | Stage::Ending(_));
        if hears {
            let heard = self.heard();
            // Then the words stand in the text field, and only the bars stay.
            let words = if heard.words.is_empty() {
                "Speak…".into()
            } else {
                String::new()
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

    fn said(words: &str, done: bool) -> Heard {
        Heard {
            number: 1,
            words: words.into(),
            level: 0.5,
            done: done.then(|| Ok(words.into())),
        }
    }

    #[test]
    fn words_are_written_while_they_are_said() {
        let (mut app, todo, now) = app();
        assert!(!app.busy());
        app.keys(true, ms(0));
        assert_eq!(app.tick(ms(100), fine), None);
        assert!(todo.try_recv().is_err() && app.shown().is_none());
        app.tick(ms(230), fine);
        assert!(matches!(todo.try_recv(), Ok(Job::Begin(1, _))));
        assert_eq!(app.shown().unwrap().words, "Speak…");
        now.set(said("আমি", false));
        assert_eq!(app.tick(ms(500), fine).as_deref(), Some("আমি"));
        assert_eq!(app.shown().unwrap().words, "");
        // Each word once.
        assert_eq!(app.tick(ms(530), fine), None);
        now.set(said("আমি ভাল", false));
        assert_eq!(app.tick(ms(800), fine).as_deref(), Some(" ভাল"));
        app.keys(false, ms(900));
        assert!(matches!(todo.try_recv(), Ok(Job::End)));
        now.set(said("আমি ভালো", false));
        assert_eq!(app.tick(ms(930), fine).as_deref(), Some("ো"));
        now.set(said("আমি ভালো আছি", true));
        assert_eq!(app.tick(ms(1200), fine).as_deref(), Some(" আছি "));
        assert_eq!(app.last, "আমি ভালো আছি");
        assert!(!app.busy() && app.shown().is_none());
        // The next time starts with nothing of the last.
        app.keys(true, ms(2000));
        assert_eq!(app.tick(ms(2300), fine), None);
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
    fn another_key_while_speaking_writes_no_more() {
        let (mut app, todo, now) = app();
        app.keys(true, ms(0));
        app.tick(ms(300), fine);
        now.set(said("আমি", false));
        app.other_key();
        assert_eq!(app.last, "আমি");
        assert!(matches!(todo.try_recv(), Ok(Job::Begin(..))));
        assert!(matches!(todo.try_recv(), Ok(Job::Cancel)));
        now.set(Heard {
            number: 1,
            done: Some(Ok("না".into())),
            ..Heard::default()
        });
        assert_eq!(app.tick(ms(400), fine), None);
        app.keys(false, ms(500));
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
}
