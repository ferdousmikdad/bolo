// Away from the page: brings the voice model, keeps it for the next time, and
// turns sound into words. The sound goes nowhere else.

// The part of Node.js' "path" that the engine asks for.
const tidy = path => {
  const names = [];
  for (const name of path.split("/")) {
    if (name === "..") names.pop();
    else if (name && name !== ".") names.push(name);
  }
  return (path.startsWith("/") ? "/" : "") + names.join("/") || ".";
};
self.enginePath = {
  isAbsolute: path => path.startsWith("/"),
  normalize: tidy,
  join: (...paths) => tidy(paths.filter(Boolean).join("/")),
  basename: path => path.replace(/\/+$/, "").split("/").pop(),
  dirname: path => tidy(path.replace(/\/+$/, "").replace(/[^/]*$/, "") || "."),
  resolve: (...paths) => tidy(paths.reduce((all, path) => path.startsWith("/") ? path : `${all}/${path}`, "/")),
  relative: (from, to) => {
    const [a, b] = [from, to].map(path => tidy(path).split("/").filter(Boolean));
    while (a.length && a[0] === b[0]) a.shift(), b.shift();
    return [...a.map(() => ".."), ...b].join("/");
  },
};
self.enginePath.posix = self.enginePath;

importScripts("/engine/engine.js", "/engine/asr.js");

const KEPT = "bolo-model";
let engine, stream;

class Download extends Error {}

/** One piece, from last time or from the internet. */
async function piece(shelf, url, size, more) {
  const old = await shelf?.match(url);
  if (old) {
    const bytes = new Uint8Array(await old.arrayBuffer());
    if (bytes.length === size) return more(size), bytes;
  }
  const bytes = new Uint8Array(size);
  let at = 0;
  try {
    const answer = await fetch(url);
    if (!answer.ok) throw new Error(answer.status);
    const reader = answer.body.getReader();
    for (let next; !(next = await reader.read()).done; at += next.value.length) {
      bytes.set(next.value, at);
      more(next.value.length);
    }
  } catch (error) {
    throw new Download(error);
  }
  if (at !== size) throw new Download("not complete");
  // No room to keep it is no reason to stop.
  await shelf?.put(url, new Response(bytes)).catch(() => {});
  return bytes;
}

async function load() {
  let files;
  try {
    const answer = await fetch("/engine/files.json");
    if (!answer.ok) throw new Error(answer.status);
    files = await answer.json();
  } catch (error) {
    throw new Download(error);
  }
  const shelf = await self.caches?.open(KEPT).catch(() => undefined);
  const urls = files.flatMap(file => file.parts.map(part => part.url));
  // What an older version left.
  for (const old of await shelf?.keys() ?? []) {
    if (!urls.includes(new URL(old.url).pathname)) await shelf.delete(old);
  }

  const all = files.reduce((sum, file) => sum + file.size, 0);
  let done = 0, told = 0;
  const more = count => {
    done += count;
    if (done === all || Date.now() - told > 100) {
      told = Date.now();
      postMessage({ done, all });
    }
  };
  const have = {};
  await Promise.all(files.map(async file => {
    const pieces = await Promise.all(file.parts.map(part => piece(shelf, part.url, part.size, more)));
    const whole = new Uint8Array(file.size);
    let at = 0;
    for (const one of pieces) whole.set(one, at), at += one.length;
    have[file.name] = whole;
  }));

  const module = { wasmBinary: have["engine.wasm"], print() {}, printErr() {} };
  await Module(module);
  const names = ["encoder.onnx", "decoder.onnx", "joiner.onnx", "tokens.txt"];
  for (const name of names) module.FS.writeFile("/" + name, have[name], { canOwn: true });
  // The same as in src/engine.rs of the app.
  engine = createOnlineRecognizer(module, {
    featConfig: { sampleRate: 16000, featureDim: 80 },
    modelConfig: {
      transducer: { encoder: "/encoder.onnx", decoder: "/decoder.onnx", joiner: "/joiner.onnx" },
      tokens: "/tokens.txt", numThreads: 1, provider: "cpu", debug: 0,
    },
    decodingMethod: "greedy_search", maxActivePaths: 4, enableEndpoint: 0,
  });
  // The engine has its own copy now.
  for (const name of names) module.FS.unlink("/" + name);
}

function hear(sound, rate) {
  stream.acceptWaveform(rate, sound);
  work();
}

function work() {
  while (engine.isReady(stream)) engine.decode(stream);
}

const words = () => engine.getResult(stream).text.replaceAll("<unk>", " ").split(/\s+/).filter(Boolean).join(" ");

const loading = load().then(() => postMessage({ ready: true }), error => {
  console.error(error);
  postMessage({ failed: error instanceof Download ? "download" : "start" });
});

onmessage = async ({ data }) => {
  await loading;
  if (data.start) {
    stream?.free();
    stream = engine.createStream();
  } else if (data.sound) {
    hear(data.sound, data.rate);
    postMessage({ words: words() });
  } else if (data.stop) {
    // A little quiet at the end lets the last word be heard.
    hear(new Float32Array(Math.round(data.rate * 0.7)), data.rate);
    stream.inputFinished();
    work();
    postMessage({ words: words(), last: true });
  }
};
