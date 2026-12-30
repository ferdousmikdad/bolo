# Bolo (বলো)

Hold a key and speak Bangla: it is written where your cursor is, while you speak. For Mac and Windows. No internet, no account.

- **Mac:** hold Control + Option. **Windows:** hold Ctrl + Win. The icon's menu has other keys, the microphone, "Copy last words" and "Start with the computer".
- No icon on the Mac? System Settings, Menu Bar has a switch for each app.
- No icon to see? Open Bolo again: the Mac shows its small window, Windows its menu, with everything and Quit.
- Press any other key while speaking, and nothing more is written.
- The microphone is open only while the key is held. The sound and the words are never kept in a file; the last words stay in memory for "Copy last words".
- It does not listen while a password is typed.
- Bangla only, and it writes no punctuation.
- Not running as administrator, it cannot write into Windows programs that do.

## Build

```
sh get.sh                      # model and engine, once
cargo test
sh installer/mac/build.sh      # target/installer/Bolo.dmg
sh installer/windows/build.sh  # target/installer/Bolo-Setup.exe
```

`bolo --file sound.wav` writes down a sound file, to check the model.

| File | What |
|---|---|
| `src/app.rs` | what happens when, the same everywhere |
| `src/worker.rs`, `src/mic.rs`, `src/engine.rs` | hearing; the model leaves the memory after 5 quiet minutes |
| `src/system/` | the key, the bubble, the menu and writing, for each system |
