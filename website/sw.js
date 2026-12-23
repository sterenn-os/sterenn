// Keeps the guide readable without the internet. Its pages, pictures and
// the style they need are fetched from the network as usual, and a copy is
// kept; offline, the copy answers. A guide page sends the list of its
// language's pages (site.js), kept in the background with their pictures. Nothing else of the
// site goes through here.

const CACHE = "guide";
// A page kept less than a week ago is not fetched again in the background
const FRESH = 7 * 24 * 3600 * 1000;

const kept = (url) =>
  url.origin === location.origin &&
  /\/(docs\/|img\/guide\/|img\/sterenn-|fonts\/|style\.css$|site\.js$)/.test(url.pathname);

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));

// One copy per address: a new version (?v=...) replaces the old one
async function keep(cache, request, response) {
  await cache.delete(request, { ignoreSearch: true });
  await cache.put(request, response);
}

self.addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  if (event.request.method !== "GET" || !kept(url)) return;
  event.respondWith((async () => {
    const cache = await caches.open(CACHE);
    try {
      const response = await fetch(event.request);
      if (response.ok) event.waitUntil(keep(cache, event.request, response.clone()));
      return response;
    } catch {
      // Else the same picture kept in WebP (the browser reads it as well),
      // or in full size instead of a smaller copy (desktop-960)
      for (const other of [url.href, url.href.replace(/\.avif(?=\?|$)/, ".webp")]) {
        const found = (await cache.match(other, { ignoreSearch: true }))
          || (await cache.match(other.replace(/-\d+(\.(?:avif|webp))(?=\?|$)/, "$1"), { ignoreSearch: true }));
        if (found) return found;
      }
      return Response.error();
    }
  })());
});

// A page the guide no longer has (not in its language's list) leaves
async function forgetGone(cache, urls) {
  const pages = new Set(urls.map((url) => new URL(url)).filter((url) => url.pathname.endsWith("/"))
    .map((url) => url.origin + url.pathname));
  const folder = [...pages].map((page) => new URL(page).pathname.match(/^(.*\/)?docs\//)?.[0]).find(Boolean);
  if (!folder) return;
  for (const request of await cache.keys()) {
    const url = new URL(request.url);
    if (url.pathname.startsWith(folder) && url.pathname.endsWith("/") && !pages.has(url.origin + url.pathname)) {
      await cache.delete(request);
    }
  }
}

async function keepGuide(urls, avif) {
  const cache = await caches.open(CACHE);
  await forgetGone(cache, urls);
  for (const url of urls) {
    if (!kept(new URL(url))) continue;
    const known = await cache.match(url, { ignoreSearch: true });
    if (known && Date.now() - Date.parse(known.headers.get("date")) < FRESH) continue;
    try {
      const response = await fetch(url);
      if (!response.ok) continue;
      await keep(cache, url, response.clone());
      if (!response.headers.get("content-type")?.startsWith("text/html")) continue;
      // The page's pictures, in the format the browser takes (AVIF offered
      // first, else the img's WebP), unless kept at that version (?v=)
      const page = await response.text();
      for (const [, offered, src] of page.matchAll(/(<source type="image\/avif"[^>]*>)?<img\b[^>]*?\ssrc="([^"]+)"/g)) {
        const picture = new URL(avif && offered ? src.replace(/\.webp(?=\?|$)/, ".avif") : src, url).href;
        if (!kept(new URL(picture)) || (await cache.match(picture))) continue;
        const image = await fetch(picture);
        if (!image.ok) continue;
        await keep(cache, picture, image);
        // A WebP copy kept before is no longer needed
        const webp = picture.replace(/\.avif(?=\?|$)/, ".webp");
        if (webp !== picture) await cache.delete(webp, { ignoreSearch: true });
      }
    } catch {
      return; // offline again: the rest waits for the next visit
    }
  }
}

self.addEventListener("message", (event) => {
  if (Array.isArray(event.data?.guide)) event.waitUntil(keepGuide(event.data.guide, event.data.avif === true));
});
