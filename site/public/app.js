// The page: trying Bolo in the browser, and the downloads.
const $ = id => document.getElementById(id);
const field = $("try"), words = $("words"), speak = $("speak"), note = $("note");
const PLACE = words.placeholder;

let worker;          // hears the words, away from the page
let ready = false;   // the model is in memory
let sound;           // the open microphone

function show(state, button, message) {
  field.dataset.state = state;
  speak.textContent = button;
  if (message !== undefined) note.textContent = message;
}

function write(text) {
  words.value = text;
  field.classList.toggle("has-words", text !== "");
  words.style.height = "auto";
  words.style.height = words.scrollHeight + "px";
  words.scrollTop = words.scrollHeight;
}

function load() {
  if (!window.Worker || !window.WebAssembly || !window.AudioWorkletNode || !navigator.mediaDevices) {
    show("idle", "Try it", "This browser cannot run the voice model. Bolo for Mac or Windows does not need a browser.");
    return;
  }
  const since = Date.now();
  show("loading", "Cancel", "This happens once. The next time it is already here.");
  words.placeholder = "Voice model…";
  worker = new Worker("/listen.js");
  worker.onerror = () => failed("The voice model could not start in this browser. Bolo for Mac or Windows does not need a browser.");
  worker.onmessage = ({ data }) => {
    if (data.done !== undefined) {
      field.style.setProperty("--done", data.done / data.all);
      words.placeholder = data.done < data.all
        ? `Voice model: ${Math.round(data.done / 1e6)} of ${Math.round(data.all / 1e6)} MB`
        : "Starting the voice model…";
    } else if (data.ready) {
      ready = true;
      words.placeholder = "Click and speak Bangla";
      show("idle", "Speak", "Ready. Click Speak and say something in Bangla.");
      // It was here from last time: no need for a second click.
      if (Date.now() - since < 6000) hear();
    } else if (data.failed) {
      failed(data.failed === "download"
        ? "The download stopped. Check the internet and try again: finished parts are kept."
        : "The voice model could not start in this browser. Bolo for Mac or Windows does not need a browser.");
    } else if (data.words !== undefined) {
      write(data.words);
      if (data.last) finished();
    }
  };
}

function failed(message) {
  silence();
  worker?.terminate();
  worker = undefined;
  ready = false;
  words.placeholder = PLACE;
  field.style.removeProperty("--done");
  show("idle", "Try it", message);
}

async function hear() {
  if (sound) return;
  const mine = sound = {};
  try {
    mine.stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: false } });
    mine.context = new AudioContext();
    await mine.context.audioWorklet.addModule("/mic.js");
    await mine.context.resume();
  } catch (error) {
    if (sound === mine) silence();
    show("idle", "Speak", error.name === "NotAllowedError"
      ? "The browser does not let this page use the microphone. Allow it in the address bar, then click Speak."
      : "No microphone was found.");
    return;
  }
  if (sound !== mine) return close(mine);
  const mic = new AudioWorkletNode(mine.context, "mic", { numberOfOutputs: 0 });
  mic.port.onmessage = ({ data }) => {
    if (sound === mine) worker.postMessage({ sound: data, rate: mine.context.sampleRate }, [data.buffer]);
  };
  mine.context.createMediaStreamSource(mine.stream).connect(mic);
  worker.postMessage({ start: true });
  write("");
  words.placeholder = "Speak now…";
  show("hearing", "Stop", "Listening. Your voice stays on your device.");
}

function close(one) {
  one.stream?.getTracks().forEach(track => track.stop());
  one.context?.close();
}

function silence() {
  if (sound) close(sound);
  sound = undefined;
}

function stop() {
  const rate = sound.context.sampleRate;
  silence();
  worker.postMessage({ stop: true, rate });
  show("ending", "Speak");
}

function finished() {
  words.placeholder = "Click and speak Bangla";
  if (!words.value) return show("idle", "Speak", "I heard no words. Try again, a little closer to the microphone.");
  show("idle", "Speak", "Bolo does this in every app on your computer. ");
  const copy = document.createElement("button");
  copy.type = "button";
  copy.textContent = "Copy the words";
  copy.onclick = async () => {
    try {
      await navigator.clipboard.writeText(words.value);
      copy.textContent = "Copied";
    } catch {
      words.select();
    }
  };
  note.append(copy);
}

speak.onclick = () => {
  const state = field.dataset.state;
  if (state === "hearing") stop();
  else if (state === "loading") failed("Stopped. Finished parts are kept for the next time.");
  else if (state === "idle") ready ? hear() : load();
};
words.onclick = () => {
  if (field.dataset.state === "idle" && !words.value) speak.click();
};
// Nobody is looking: the microphone does not stay open.
document.addEventListener("visibilitychange", () => {
  if (document.hidden && field.dataset.state === "hearing") stop();
});

// The download for this computer comes first.
const windows = /Windows/.test(navigator.userAgent);
if (windows) {
  const [first, second] = [$("first"), $("second")];
  [first.href, second.href] = [second.href, first.href];
  [first.textContent, second.textContent] = [second.textContent, first.textContent];
  [first.dataset.for, second.dataset.for] = [second.dataset.for, first.dataset.for];
}
const OPEN = {
  mac: "Drag Bolo to Applications and open it. The first time, macOS blocks it, because Apple has not checked it: allow it in System Settings, Privacy & Security, Open Anyway.",
  windows: "Open Bolo-Setup.exe. If Windows shows a blue warning, because the file is not signed: More info, Run anyway.",
};
for (const link of [$("first"), $("second")]) {
  link.addEventListener("click", () => {
    $("open").textContent = OPEN[link.dataset.for];
    $("open").hidden = false;
  });
}
