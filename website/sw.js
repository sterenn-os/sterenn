// Keeps the guide readable without the internet. Its pages, pictures and
// the style they need are fetched from the network as usual, and a copy is
// kept. Offline, the copy answers. A guide page sends the list of its
// language's pages (site.js), kept in the background with their pictures.
// Any other page of the site, offline, leads to the guide's first page,
// which says so. How to withdraw this worker: docs/maintaining.md.

const CACHE = "guide";
// A page kept less than a week ago is not fetched again in the background
const FRESH = 7 * 24 * 3600 * 1000;

const kept = (url) =>
  url.origin === location.origin &&
  /\/(docs\/|img\/guide\/|img\/sterenn-|fonts\/|style\.css$|site\.js$)/.test(url.pathname);

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));

// One copy per address, whatever part of the page was asked for (#...): a
// new version (?v=...) replaces the old one, once it is there whole
async function keep(cache, url, response) {
  const address = url.split("#")[0];
  await cache.put(address, response);
  for (const copy of await cache.keys(address, { ignoreSearch: true })) {
    if (copy.url !== address) await cache.delete(copy);
  }
}

// Offline, the guide's first page in the language of the page asked for,
// or in one that is kept. Its note says why (#offline, style.css)
async function guideInstead(cache, url) {
  const root = self.registration.scope;
  const homes = (await cache.keys()).map((copy) => copy.url.split(/[?#]/)[0]).filter((copy) => copy.endsWith("/docs/"));
  // (fr/apps/ and fr/docs/ start the same way. English has no folder)
  const start = (address) => address.slice(root.length).split("/")[0];
  const home = homes.find((copy) => start(copy) === start(url.href)) ?? homes.find((copy) => copy === `${root}docs/`) ?? homes[0];
  return home ? Response.redirect(`${home}#offline`) : Response.error();
}

self.addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  const page = event.request.mode === "navigate" && url.origin === location.origin;
  if (event.request.method !== "GET" || !(kept(url) || page)) return;
  event.respondWith((async () => {
    try {
      const response = await fetch(event.request);
      if (response.status === 200 && kept(url)) {
        const copy = response.clone();
        event.waitUntil(caches.open(CACHE).then((cache) => keep(cache, url.href, copy)).catch(() => {}));
      }
      return response;
    } catch {
      const cache = await caches.open(CACHE);
      // Else the same picture kept in WebP (the browser reads it as well),
      // or in full size instead of a smaller copy (desktop-960)
      for (const other of [url.href, url.href.replace(/\.avif(?=\?|$)/, ".webp")]) {
        const found = (await cache.match(other, { ignoreSearch: true }))
          || (await cache.match(other.replace(/-\d+(\.(?:avif|webp))(?=\?|$)/, "$1"), { ignoreSearch: true }));
        if (found) return found;
      }
      return page ? guideInstead(cache, url) : Response.error();
    }
  })());
});

// A page the guide no longer has leaves. The list can be that of an old
// copy, read offline: the site has the last word
async function forgetGone(cache, urls) {
  const pages = new Set(urls.map((url) => new URL(url)).filter((url) => url.pathname.endsWith("/"))
    .map((url) => url.origin + url.pathname));
  const folder = [...pages].map((page) => new URL(page).pathname.match(/^(.*\/)?docs\//)?.[0]).find(Boolean);
  if (!folder) return;
  for (const request of await cache.keys()) {
    const url = new URL(request.url);
    if (url.pathname.startsWith(folder) && url.pathname.endsWith("/") && !pages.has(url.origin + url.pathname)
      && (await fetch(url, { method: "HEAD", cache: "no-cache" })).status === 404) {
      await cache.delete(request);
    }
  }
}

async function keepGuide(urls, avif) {
  const cache = await caches.open(CACHE);
  await forgetGone(cache, urls);
  for (const url of urls) {
    if (!kept(new URL(url))) continue;
    let copy = await cache.match(url, { ignoreSearch: true });
    if (!copy || !(Date.now() - Date.parse(copy.headers.get("date")) < FRESH)) {
      copy = await fetch(url);
      if (copy.status !== 200) continue;
      await keep(cache, url, copy.clone());
    }
    if (!copy.headers.get("content-type")?.startsWith("text/html")) continue;
    // The page's pictures, in the format the browser takes (AVIF offered
    // first, else the img's WebP), unless kept at that version (?v=). Also
    // those of a page kept before: the connection may have stopped there
    const page = await copy.text();
    for (const [, offered, src] of page.matchAll(/(<source type="image\/avif"[^>]*>)?<img\b[^>]*?\ssrc="([^"]+)"/g)) {
      const picture = new URL(avif && offered ? src.replace(/\.webp(?=\?|$)/, ".avif") : src, url).href;
      if (!kept(new URL(picture)) || (await cache.match(picture))) continue;
      const image = await fetch(picture);
      if (image.status !== 200) continue;
      await keep(cache, picture, image);
      // A WebP copy kept before is no longer needed
      const webp = picture.replace(/\.avif(?=\?|$)/, ".webp");
      if (webp !== picture) await cache.delete(webp, { ignoreSearch: true });
    }
  }
}

self.addEventListener("message", (event) => {
  if (!Array.isArray(event.data?.guide)) return;
  // (offline again, or no room left: the rest waits for the next visit)
  event.waitUntil(keepGuide(event.data.guide, event.data.avif === true).catch(() => {}));
});
