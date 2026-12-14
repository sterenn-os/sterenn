// Keeps the guide readable without the internet. Its pages, pictures and
// the style they need are fetched from the network as usual, and a copy is
// kept; offline, the copy answers. A guide page sends the list of its
// language's pages (site.js), kept in the background. Nothing else of the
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
      // A picture the browser wants in AVIF, kept only in WebP (keepGuide
      // keeps the img's): the WebP, which it reads as well
      return (await cache.match(event.request, { ignoreSearch: true }))
        || (await cache.match(url.href.replace(/\.avif(?=\?|$)/, ".webp"), { ignoreSearch: true }))
        || Response.error();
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

async function keepGuide(urls) {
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
      // The page's pictures
      const page = await response.text();
      for (const [, src] of page.matchAll(/<img src="([^"]+)"/g)) {
        const picture = new URL(src, url).href;
        if (!kept(new URL(picture)) || (await cache.match(picture, { ignoreSearch: true }))) continue;
        const image = await fetch(picture);
        if (image.ok) await keep(cache, picture, image);
      }
    } catch {
      return; // offline again: the rest waits for the next visit
    }
  }
}

self.addEventListener("message", (event) => {
  if (Array.isArray(event.data?.guide)) event.waitUntil(keepGuide(event.data.guide));
});
