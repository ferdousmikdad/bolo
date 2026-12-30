//! Hears and writes down, on a thread of its own. The model is read when the
//! user first speaks and leaves the memory after some minutes of quiet.

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard,
        mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel},
    },
    thread,
    time::{Duration, Instant},
};

use crate::{
    engine::{Engine, Voice},
    mic,
};

/// The model leaves the memory after this long with no speaking.
const IDLE: Duration = Duration::from_secs(300);
/// The end of the last word often comes after the key was let go.
const TAIL: Duration = Duration::from_millis(250);
/// A microphone that gives nothing for this long is not there.
const DEAF: Duration = Duration::from_secs(3);
const LONGEST: Duration = Duration::from_secs(600);
const TURN: Duration = Duration::from_millis(30);

pub enum Job {
    /// Open this microphone and hear.
    Begin(u64, String),
    End,
    Cancel,
}

/// What of one time of speaking is known.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    /// Which time it is.
    pub number: u64,
    pub words: String,
    /// How loud it is now, 0 to 1.
    pub level: f32,
    pub done: Option<Result<String, String>>,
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
}

pub struct Places {
    pub libraries: PathBuf,
    pub model: PathBuf,
}

pub fn start(places: Places) -> (Sender<Job>, Now) {
    let (jobs, todo) = channel();
    let now = Now::default();
    let ours = now.clone();
    thread::spawn(move || run(&places, &todo, &ours));
    (jobs, now)
}

fn run(places: &Places, todo: &Receiver<Job>, now: &Now) {
    let voice = Voice::load(&places.libraries);
    let mut engine: Option<Engine> = None;
    loop {
        match todo.recv_timeout(IDLE) {
            Err(RecvTimeoutError::Timeout) => engine = None,
            Err(RecvTimeoutError::Disconnected) => return,
            Ok(Job::Begin(number, microphone)) => {
                *now.lock() = Heard {
                    number,
                    ..Heard::default()
                };
                let done = match &voice {
                    Ok(voice) => hear(voice, places, &mut engine, &microphone, todo, now),
                    Err(why) => Err(why.clone()),
                };
                let mut heard = now.lock();
                heard.level = 0.0;
                heard.done = Some(done);
            }
            Ok(Job::End | Job::Cancel) => {}
        }
    }
}

/// From opening the microphone to the last word.
fn hear<'a>(
    voice: &'a Voice,
    places: &Places,
    engine: &mut Option<Engine<'a>>,
    microphone: &str,
    todo: &Receiver<Job>,
    now: &Now,
) -> Result<String, String> {
    // First the microphone: what is said while the model is read waits.
    let open = mic::open(microphone)?;
    let start = Instant::now();
    if engine.is_none() {
        *engine = Some(voice.engine(&places.model)?);
    }
    let Some(engine) = engine else {
        return Err("The voice model could not be read.".into());
    };
    let mut listen = engine.listen();
    let (mut ends, mut last, mut any) = (None, Instant::now(), false);
    loop {
        match todo.try_recv() {
            Ok(Job::End) => ends = Some(Instant::now() + TAIL),
            Ok(Job::Cancel) | Err(TryRecvError::Disconnected) => return Ok(String::new()),
            _ => {}
        }
        if start.elapsed() > LONGEST && ends.is_none() {
            ends = Some(Instant::now());
        }
        match open.sound.recv_timeout(TURN) {
            Ok(mut sound) => {
                // What waited comes in one go.
                sound.extend(open.sound.try_iter().flatten());
                last = Instant::now();
                any |= sound.iter().any(|one| *one != 0.0);
                listen.hear(&sound, open.rate);
                let mut heard = now.lock();
                heard.level = loud(&sound);
                heard.words = listen.words();
            }
            // Its end, as when it is pulled out: keep what was said.
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) if last.elapsed() > DEAF => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if ends.is_some_and(|end| Instant::now() >= end) {
            break;
        }
    }
    let rate = open.rate;
    let rest: Vec<f32> = open.sound.try_iter().flatten().collect();
    drop(open);
    listen.hear(&rest, rate);
    if !any && start.elapsed() > Duration::from_millis(700) {
        return Err(crate::system::NO_SOUND.into());
    }
    Ok(listen.end(rate))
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
