//! The model that turns Bangla speech into words, through sherpa-onnx's own
//! library. All of it on this computer.

use std::{
    ffi::{CStr, CString, c_char, c_float, c_int, c_void},
    path::Path,
    ptr::null,
};

use crate::system::Library;

#[repr(C)]
#[derive(Clone, Copy)]
struct Transducer {
    encoder: *const c_char,
    decoder: *const c_char,
    joiner: *const c_char,
}

/// As in `c-api.h` of sherpa-onnx 2.0.4. What is not used stays empty.
#[repr(C)]
#[derive(Clone, Copy)]
struct Model {
    transducer: Transducer,
    paraformer: [*const c_char; 2],
    zipformer2_ctc: *const c_char,
    tokens: *const c_char,
    num_threads: i32,
    provider: *const c_char,
    debug: i32,
    model_type: *const c_char,
    modeling_unit: *const c_char,
    bpe_vocab: *const c_char,
    tokens_buf: *const c_char,
    tokens_buf_size: i32,
    nemo_ctc: *const c_char,
    t_one_ctc: *const c_char,
    kaldi: *const c_char,
}

#[repr(C)]
struct Config {
    sample_rate: i32,
    feature_dim: i32,
    model: Model,
    decoding_method: *const c_char,
    max_active_paths: i32,
    enable_endpoint: i32,
    rules: [c_float; 3],
    hotwords_file: *const c_char,
    hotwords_score: c_float,
    fst_graph: *const c_char,
    fst_max_active: i32,
    rule_fsts: *const c_char,
    rule_fars: *const c_char,
    blank_penalty: c_float,
    hotwords_buf: *const c_char,
    hotwords_buf_size: i32,
    homophones: [*const c_char; 3],
}

/// The beginning of the result; only the text is read.
#[repr(C)]
struct Said {
    text: *const c_char,
}

type Ptr = *const c_void;

struct Calls {
    create: unsafe extern "C" fn(*const Config) -> Ptr,
    destroy: unsafe extern "C" fn(Ptr),
    stream: unsafe extern "C" fn(Ptr) -> Ptr,
    end_stream: unsafe extern "C" fn(Ptr),
    accept: unsafe extern "C" fn(Ptr, i32, *const c_float, i32),
    ready: unsafe extern "C" fn(Ptr, Ptr) -> c_int,
    decode: unsafe extern "C" fn(Ptr, Ptr),
    result: unsafe extern "C" fn(Ptr, Ptr) -> *const Said,
    end_result: unsafe extern "C" fn(*const Said),
    finished: unsafe extern "C" fn(Ptr),
}

/// The library, loaded once and kept until the program ends.
pub struct Voice(Calls);

impl Voice {
    #[allow(clippy::missing_transmute_annotations)]
    pub fn load(libraries: &Path) -> Result<Self, String> {
        let library = Library::load(libraries)?;
        // SAFETY: each name has the form given above in this version.
        unsafe {
            use std::mem::transmute;
            Ok(Self(Calls {
                create: transmute::<Ptr, _>(library.find(c"SherpaOnnxCreateOnlineRecognizer")?),
                destroy: transmute::<Ptr, _>(library.find(c"SherpaOnnxDestroyOnlineRecognizer")?),
                stream: transmute::<Ptr, _>(library.find(c"SherpaOnnxCreateOnlineStream")?),
                end_stream: transmute::<Ptr, _>(library.find(c"SherpaOnnxDestroyOnlineStream")?),
                accept: transmute::<Ptr, _>(library.find(c"SherpaOnnxOnlineStreamAcceptWaveform")?),
                ready: transmute::<Ptr, _>(library.find(c"SherpaOnnxIsOnlineStreamReady")?),
                decode: transmute::<Ptr, _>(library.find(c"SherpaOnnxDecodeOnlineStream")?),
                result: transmute::<Ptr, _>(library.find(c"SherpaOnnxGetOnlineStreamResult")?),
                end_result: transmute::<Ptr, _>(
                    library.find(c"SherpaOnnxDestroyOnlineRecognizerResult")?,
                ),
                finished: transmute::<Ptr, _>(
                    library.find(c"SherpaOnnxOnlineStreamInputFinished")?,
                ),
            }))
        }
    }

    /// Reads the model into memory: about a second.
    pub fn engine(&self, model: &Path) -> Result<Engine<'_>, String> {
        const BROKEN: &str = "The voice model is missing. Install Bolo again.";
        let tokens = std::fs::read(model.join("tokens.txt")).map_err(|_| BROKEN)?;
        for name in ["encoder.onnx", "decoder.onnx", "joiner.onnx"] {
            if !model.join(name).is_file() {
                return Err(BROKEN.into());
            }
        }
        // Short names from inside the folder: its own path may have letters
        // that the library does not read on Windows.
        std::env::set_current_dir(model).map_err(|_| BROKEN)?;
        let size = i32::try_from(tokens.len()).map_err(|_| BROKEN)?;
        let tokens = CString::new(tokens).map_err(|_| BROKEN)?;
        let empty = c"".as_ptr();
        let config = Config {
            sample_rate: 16_000,
            feature_dim: 80,
            model: Model {
                transducer: Transducer {
                    encoder: c"encoder.onnx".as_ptr(),
                    decoder: c"decoder.onnx".as_ptr(),
                    joiner: c"joiner.onnx".as_ptr(),
                },
                paraformer: [empty; 2],
                zipformer2_ctc: empty,
                tokens: empty,
                num_threads: 2,
                provider: c"cpu".as_ptr(),
                debug: 0,
                model_type: empty,
                modeling_unit: empty,
                bpe_vocab: empty,
                tokens_buf: tokens.as_ptr(),
                tokens_buf_size: size,
                nemo_ctc: empty,
                t_one_ctc: empty,
                kaldi: empty,
            },
            // This way only adds words and never changes one: what is written
            // while the user speaks can stay.
            decoding_method: c"greedy_search".as_ptr(),
            max_active_paths: 4,
            enable_endpoint: 0,
            rules: [0.0; 3],
            hotwords_file: empty,
            hotwords_score: 0.0,
            fst_graph: empty,
            fst_max_active: 0,
            rule_fsts: empty,
            rule_fars: empty,
            blank_penalty: 0.0,
            hotwords_buf: null(),
            hotwords_buf_size: 0,
            homophones: [empty; 3],
        };
        // SAFETY: every text lives through the call, which copies them.
        let engine = unsafe { (self.0.create)(&config) };
        if engine.is_null() {
            return Err(BROKEN.into());
        }
        Ok(Engine {
            calls: &self.0,
            engine,
        })
    }
}

/// The model in memory.
pub struct Engine<'a> {
    calls: &'a Calls,
    engine: Ptr,
}

impl Engine<'_> {
    pub fn listen(&self) -> Listen<'_> {
        Listen {
            engine: self,
            // SAFETY: the engine lives as long as what it gives.
            stream: unsafe { (self.calls.stream)(self.engine) },
        }
    }
}

impl Drop for Engine<'_> {
    fn drop(&mut self) {
        // SAFETY: made by the library, and no stream of it is left.
        unsafe { (self.calls.destroy)(self.engine) }
    }
}

/// One time of speaking.
pub struct Listen<'a> {
    engine: &'a Engine<'a>,
    stream: Ptr,
}

impl Listen<'_> {
    /// One channel, at any rate.
    pub fn hear(&mut self, sound: &[f32], rate: u32) {
        let (Ok(rate), Ok(count)) = (i32::try_from(rate), i32::try_from(sound.len())) else {
            return;
        };
        // SAFETY: the sound is read during the call only.
        unsafe { (self.engine.calls.accept)(self.stream, rate, sound.as_ptr(), count) };
        self.work();
    }

    fn work(&mut self) {
        let (calls, engine) = (self.engine.calls, self.engine.engine);
        // SAFETY: both were made by the library and live.
        unsafe {
            while (calls.ready)(engine, self.stream) != 0 {
                (calls.decode)(engine, self.stream);
            }
        }
    }

    /// The words up to now.
    pub fn words(&self) -> String {
        let calls = self.engine.calls;
        // SAFETY: the result is copied before it is given back.
        unsafe {
            let said = (calls.result)(self.engine.engine, self.stream);
            if said.is_null() {
                return String::new();
            }
            let text = if (*said).text.is_null() {
                String::new()
            } else {
                CStr::from_ptr((*said).text).to_string_lossy().into_owned()
            };
            (calls.end_result)(said);
            tidy(&text)
        }
    }

    /// No more comes. A little quiet at the end lets the last word be heard.
    pub fn end(mut self, rate: u32) -> String {
        self.hear(&vec![0.0; rate as usize * 7 / 10], rate);
        // SAFETY: as above.
        unsafe { (self.engine.calls.finished)(self.stream) };
        self.work();
        self.words()
    }
}

impl Drop for Listen<'_> {
    fn drop(&mut self) {
        // SAFETY: made by the library.
        unsafe { (self.engine.calls.end_stream)(self.stream) }
    }
}

fn tidy(text: &str) -> String {
    let text = text.replace("<unk>", " ");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wav;

    fn root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
    }

    #[test]
    fn it_hears_bangla_also_in_small_pieces() {
        let voice = Voice::load(&crate::system::places().libraries).unwrap();
        let engine = voice.engine(&crate::system::places().model).unwrap();
        for (file, has) in [("0.wav", "ঘণ্টায় টুইট করছেন"), ("1.wav", "তোমার দেশের জন্য")]
        {
            let (sound, rate) = wav::read(&root().join("tests/sound").join(file)).unwrap();
            let mut listen = engine.listen();
            let (mut live, mut before) = (0, String::new());
            for piece in sound.chunks(480) {
                listen.hear(piece, rate);
                let words = listen.words();
                assert!(words.starts_with(&before), "{before} became {words}");
                live = live.max(words.chars().count());
                before = words;
            }
            let words = listen.end(rate);
            println!("{words}");
            assert!(words.starts_with(&before), "{before} became {words}");
            // The model may write য় in one sign or two.
            let plain = |text: &str| text.replace("\u{9af}\u{9bc}", "\u{9df}");
            assert!(plain(&words).contains(&plain(has)), "{words}");
            assert!(live > 20, "nothing was shown while speaking");
        }
        // Quiet gives nothing.
        let mut listen = engine.listen();
        listen.hear(&vec![0.0; 32_000], 16_000);
        assert_eq!(listen.end(16_000), "");
    }

    #[test]
    fn words_are_tidy() {
        assert_eq!(tidy("  আমি <unk>  ভালো "), "আমি ভালো");
    }
}
