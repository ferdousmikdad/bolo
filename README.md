<p align="center">
  <img src="assets/icon.png" width="128" alt="Bolo icon">
</p>

<h1 align="center">Bolo (বলো)</h1>

<p align="center">
  Hold a key, speak Bangla, and your words are typed where your cursor is.<br>
  Free and open source, for Mac and Windows. Works offline.
</p>

Bolo is a small dictation app that lives in the menu bar on a Mac and in the notification area on Windows. It types into the app you are already using, while you are still speaking. Speech is recognised on your own computer: there is no account and no cloud service.

## Features

- **Types as you speak**, in the text field you are already in.
- **Private.** The microphone is open only while you hold the key. Your voice and your words are never saved to a file.
- **Offline.** The speech model is part of the app.
- **Stays out of password fields.** Bolo does not listen while a password is being typed.
- **Light when idle.** The model is unloaded from memory after 5 minutes without use.

## How to use it

1. Click into any text field.
2. Hold the shortcut and speak Bangla.
3. Let go when you are done.

| | Default shortcut | Other choices |
|---|---|---|
| **Mac** | Control + Option | Right Command, Fn (Globe) |
| **Windows** | Ctrl + Win | Right Ctrl |

Press any other key while speaking to stop the typing. The Bolo menu lets you change the shortcut or the microphone, copy your last words, and choose whether Bolo starts with the computer.

On a Mac, Bolo needs two permissions in **System Settings > Privacy & Security**: *Microphone*, to hear you, and *Accessibility*, to type for you.

If you cannot find the icon, open Bolo again. The Mac shows its window and Windows shows its menu.

## Requirements

- **Mac:** macOS 13 or later, Apple silicon or Intel
- **Windows:** 64-bit Windows 10 or 11

## Limitations

- Bolo understands Bangla only and does not add punctuation.
- It makes mistakes. The model's authors report a word error rate of 17.9% on the Common Voice Bangla test and 20.6% on FLEURS, which is roughly one word in five or six. Expect more errors with background noise.
- On Windows, Bolo cannot type into programs that run as administrator unless Bolo does too.

## Speech model and credits

Bolo did not train its own speech model. It is built on the work of others:

| What | Made by | License |
|---|---|---|
| Speech model: [vosk-model-small-streaming-bn](https://huggingface.co/alphacep/vosk-model-small-streaming-bn) | [Alpha Cephei](https://alphacephei.com/vosk), the makers of Vosk | Apache-2.0 |
| [Copy of that model for sherpa-onnx](https://huggingface.co/csukuangfj2/sherpa-onnx-streaming-zipformer-bn-vosk-2026-02-09), which Bolo downloads | [csukuangfj2](https://huggingface.co/csukuangfj2) on Hugging Face | Apache-2.0 |
| Speech engine: [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) 2.0.4 | The k2-fsa project | Apache-2.0 |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime), which runs the model | Microsoft | MIT |

The model is a small streaming Zipformer2, trained by Alpha Cephei with [icefall](https://github.com/k2-fsa/icefall). Bolo uses it unchanged. Thank you to everyone behind these projects.

Bolo is an independent project and is not affiliated with or endorsed by any of them. Full notices are in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## Build from source

You need [Rust](https://rustup.rs). The model and engine are not stored in this repository; `get.sh` downloads them and verifies their checksums.

```sh
git clone https://github.com/ferdousmikdad/bolo.git
cd bolo
sh get.sh      # download the model and engine, once
cargo test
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

To try the model on a recording, without a microphone:

```sh
cargo run --release -- --file sound.wav
```

### Where things are

| Path | What it does |
|---|---|
| `src/app.rs` | The main logic, shared by both systems |
| `src/worker.rs`, `src/mic.rs`, `src/engine.rs` | Microphone and speech recognition |
| `src/system/` | Shortcut, on-screen bubble, menu and typing for each system |
| `installer/` | Installers for Mac and Windows |

## License

Bolo's own code is released under the [MIT License](LICENSE), © 2026 Ferdous Mikdad. The speech model, the engine and the libraries keep their own licenses, listed above and in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
