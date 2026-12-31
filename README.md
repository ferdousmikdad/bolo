<p align="center">
  <img src="assets/icon.png" width="128" alt="Bolo icon">
</p>

<h1 align="center">Bolo (বলো)</h1>

<p align="center">
  Speak, and it is written: in Bolo, or wherever your cursor is.<br>
  Free and open source, for Mac and Windows. 78 languages and scripts.
</p>

Bolo is a small dictation app that lives in the menu bar on a Mac and near the clock on Windows. Press a shortcut in any app and your words are typed there, or click Bolo's icon to speak in its panel and find what you said before. Speech is recognised on your own computer: there is no account and no cloud service.

## Features

- **Small.** The app holds no speech model. It downloads English when it first starts (33 MB), and other languages when you choose them (30 to 40 MB each).
- **Out of the way.** No icon in the Dock or taskbar. Click Bolo's icon for a small panel, click elsewhere and it is gone. One button makes it a large window.
- **Everything you said**, in one place: copy, edit or delete it at any time.
- **Saved for later:** keep a transcript or write a note. Notes can always be edited and save themselves.
- **Several languages at once.** Turn on *Detect the language* and tick the ones you speak, for example English and Bengali. Bolo moves between them when you pause. If you speak one you did not tick, it offers to add it.
- **Your own shortcut:** press it once to start and again to stop, or hold it while you speak.
- **Types in other apps** while you speak, with punctuation. The newest few words wait until they are certain.
- **Offline** once a language is downloaded.
- **Stays out of password fields.** Bolo does not listen while a password is being typed.
- **Light when idle.** The model is unloaded from memory after 5 minutes without use.

## How to use it

**In any other app:** click into a text field, press the shortcut, speak, and press it again. If you would rather hold it while you speak, turn off *Press once to start and stop* in the settings.

**In Bolo:** click its icon, press the microphone, speak, and press it again when you are done. Escape throws it away. Choose the language in the same box. *History* has all you said, and *Saved* your notes; the button with the two arrows opens a large window with both. A right click on the icon opens a menu with the settings and Quit.

If you do not see the icon on Windows, click the small arrow **^** near the clock and drag Bolo out.

| | Default shortcut | Other choices |
|---|---|---|
| **Mac** | Control + Option | Right Option, Right Command, Fn (Globe), or your own |
| **Windows** | Ctrl + Win | Right Ctrl, or your own |

Your own shortcut can be Control, Option, Shift or Command (on Windows Ctrl, Alt, Shift or Win) alone or together, any of these with a letter, number or Space, or an F key.

Press Escape to stop the typing at once; if you hold the shortcut, any other key does it. The settings also hold the microphone, light or dark, whether Bolo starts with the computer, and whether it tells you about new versions. Closing the panel or the window leaves Bolo running, so the shortcut keeps working.

On a Mac, Bolo needs *Microphone* to hear you and, only for typing in other apps, *Accessibility*. Both are in **System Settings > Privacy & Security**.

## What is kept, and where

What you say and your notes are saved in a file on your computer, so you can find them again. They are never sent anywhere. The sound is never saved. The microphone is open only while you hold the shortcut, or from the press that starts it to the one that stops it, and at most 10 minutes at a time. Bolo uses the internet only to download languages from Hugging Face, checking each file, and to ask its own website once a day for the number of the newest version. Nothing about you is sent with that, and the settings can turn it off.

| | Words and notes | Languages |
|---|---|---|
| **Mac** | `~/Library/Application Support/Bolo/words.json` | `~/Library/Application Support/Bolo/languages` |
| **Windows** | `%APPDATA%\Bolo\words.json` | `%LOCALAPPDATA%\Bolo\languages` |

## Requirements

- **Mac:** macOS 13 or later, Apple silicon or Intel
- **Windows:** 64-bit Windows 10 or 11, with Microsoft Edge WebView2 (part of Windows 11, and of most Windows 10)

## Limitations

- It makes mistakes. The engine's authors report these word error rates on FLEURS and Common Voice 17: English 7.8% and 13.5%, Bengali 14.4% and 9.9%. [Their full table](https://github.com/dkaraush/tinyasr#models) has the other languages. Expect more errors with background noise.
- Detecting the language takes a second or two of speech, and can mix up languages that sound alike. Bolo looks for another language only after a short pause (about half a second), not in the middle of a sentence: an English word inside a Bengali sentence is written in Bengali letters.
- On Windows, Bolo cannot type into programs that run as administrator unless Bolo does too.

## Speech model and credits

Bolo did not train its own speech models. It is built on the work of others:

| What | Made by | License |
|---|---|---|
| Speech engine: [tinyasr](https://github.com/dkaraush/tinyasr) | dkaraush | Apache-2.0 |
| Speech models and language detection: [TinyASR](https://huggingface.co/TelegramMessenger/TinyASR), which Bolo downloads | TelegramMessenger on Hugging Face | Apache-2.0 |
| [Silero VAD](https://github.com/snakers4/silero-vad), which tells speech from quiet | Silero Team | MIT |

Bolo uses them unchanged. Thank you to everyone behind these projects.

Bolo is an independent project and is not affiliated with or endorsed by any of them. Full notices are in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## Build from source

You need [Rust](https://rustup.rs).

```sh
git clone https://github.com/ferdousmikdad/bolo.git
cd bolo
cargo test     # downloads English and Bengali into target/, once
```

**Mac installer**, built on a Mac:

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
sh installer/mac/build.sh      # target/installer/Bolo.dmg
```

The app is not notarised by Apple, so another Mac blocks it the first time. Allow it in **System Settings > Privacy & Security > Open Anyway**.

**Windows installer**, built on a Mac or Linux with `mingw-w64` and `makensis`:

```sh
rustup target add x86_64-pc-windows-gnu
sh installer/windows/build.sh  # target/installer/Bolo-Setup.exe
```

To try a language on a 16-bit WAV recording, without a microphone (`en+bn` for both):

```sh
cargo run --release -- --file sound.wav bn
```

### Where things are

| Path | What it does |
|---|---|
| `src/app.rs` | The main logic, shared by both systems |
| `src/page.html`, `src/page.rs` | The window, shared by both systems |
| `src/shortcut.rs` | The keys that can be a shortcut |
| `src/worker.rs`, `src/mic.rs`, `src/engine.rs` | Microphone and speech recognition |
| `src/mixed.rs` | Moving between languages |
| `src/languages.rs`, `src/shelf.rs` | The languages and their download |
| `src/store.rs` | What was said, and the notes |
| `src/system/` | Window, shortcut, on-screen bubble, menu and typing for each system |
| `tinyasr/` | The speech engine, copied unchanged |
| `installer/` | Installers for Mac and Windows |

## License

Bolo's own code is released under the [MIT License](LICENSE), © 2026 Ferdous Mikdad. The speech engine, the models and the libraries keep their own licenses, listed above and in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
