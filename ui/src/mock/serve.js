// A service worker that stands in for the `snap` protocol. The page makes the bytes, and this hands them
// out with ranges, so that everything else works as it does in the app.

/** @type {Map<string, Promise<Blob>>} */
const kept = new Map();

addEventListener("install", () => self.skipWaiting());
addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));

addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  if (url.origin === location.origin && url.pathname.startsWith("/snap/")) event.respondWith(answer(event, url));
});

async function answer(event, url) {
  const name = decodeURIComponent(url.pathname.slice(6)) + url.search;
  const get = () => {
    if (!kept.has(name)) {
      const asked = ask(event.clientId, name);
      kept.set(name, asked);
      asked.catch(() => kept.delete(name));
      if (kept.size > 400) kept.delete(kept.keys().next().value);
    }
    return kept.get(name);
  };
  let blob;
  try {
    // Once more, since the first may have been asked of a page that is closed by now.
    blob = await get().catch(get);
  } catch {
    return new Response(null, { status: 404 });
  }
  const range = /bytes=(\d+)-(\d*)/.exec(event.request.headers.get("range") ?? "");
  if (!range) return new Response(blob, { headers: { "Content-Type": blob.type, "Accept-Ranges": "bytes" } });
  const from = Number(range[1]);
  const to = Math.min(blob.size - 1, range[2] ? Number(range[2]) : Infinity);
  return new Response(blob.slice(from, to + 1), {
    status: 206,
    headers: { "Content-Type": blob.type, "Accept-Ranges": "bytes", "Content-Range": `bytes ${from}-${to}/${blob.size}` },
  });
}

async function ask(clientId, name) {
  const client = await self.clients.get(clientId);
  if (!client) throw new Error("nobody to ask");
  return new Promise((done, fail) => {
    const { port1, port2 } = new MessageChannel();
    const watch = setInterval(async () => {
      if (await self.clients.get(clientId)) return;
      clearInterval(watch);
      fail(new Error("the page is gone"));
    }, 500);
    port1.onmessage = ({ data }) => {
      clearInterval(watch);
      data ? done(data) : fail(new Error(name));
    };
    client.postMessage({ snap: name }, [port2]);
  });
}
