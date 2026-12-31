// Sends visitors to https, and gives out the installers. Cloudflare takes files of up to 25 MB, so each
// one lies there in parts and is put together on its way out.
import files from "../target/site/downloads.json";

export default {
  async fetch(request, env, context) {
    const url = new URL(request.url);
    // Without https a browser gives no microphone.
    if (url.protocol === "http:" && url.hostname === "bolo.ferdousmikdad.com") {
      url.protocol = "https:";
      return Response.redirect(url, 301);
    }
    if (url.pathname === "/") return env.ASSETS.fetch(request);
    const file = files[url.pathname];
    if (!file) return new Response("Not found", { status: 404 });
    if (request.method !== "GET" && request.method !== "HEAD") {
      return new Response("Not allowed", { status: 405, headers: { Allow: "GET, HEAD" } });
    }

    const tag = `"${file.sum}"`;
    const headers = new Headers({
      "Content-Type": file.type,
      "Content-Disposition": `attachment; filename="${file.name}"`,
      "Cache-Control": "public, max-age=300, no-transform",
      "Accept-Ranges": "bytes",
      "X-Content-Type-Options": "nosniff",
      ETag: tag,
    });

    // A download that broke off goes on where it stopped.
    let from = 0, to = file.size - 1, status = 200;
    const range = /^bytes=(\d+)-(\d*)$/.exec(request.headers.get("Range") ?? "");
    if (range && (request.headers.get("If-Range") ?? tag) === tag) {
      from = Number(range[1]);
      if (range[2]) to = Math.min(to, Number(range[2]));
      if (from > to) {
        return new Response(null, { status: 416, headers: { "Content-Range": `bytes */${file.size}` } });
      }
      status = 206;
      headers.set("Content-Range", `bytes ${from}-${to}/${file.size}`);
    }
    headers.set("Content-Length", String(to - from + 1));
    if (request.method === "HEAD") return new Response(null, { status, headers });

    const { readable, writable } = new FixedLengthStream(to - from + 1);
    const send = async () => {
      let start = 0;
      for (const part of file.parts) {
        const [a, b] = [Math.max(from - start, 0), Math.min(to - start + 1, part.size)];
        start += part.size;
        if (a >= b) continue;
        const answer = await env.ASSETS.fetch(new URL(part.url, request.url));
        if (!answer.ok) throw new Error(`${part.url}: ${answer.status}`);
        if (a === 0 && b === part.size) {
          await answer.body.pipeTo(writable, { preventClose: true });
        } else {
          const writer = writable.getWriter();
          await writer.write(new Uint8Array(await answer.arrayBuffer(), a, b - a));
          writer.releaseLock();
        }
      }
      await writable.close();
    };
    // The visitor may leave in the middle.
    context.waitUntil(send().catch(error => writable.abort(error).catch(() => {})));
    return new Response(readable, { status, headers });
  },
};
