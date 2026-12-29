// The guide stays readable without the internet: its pages and all their
// pictures, once one page was open, even when the connection stopped in the
// middle. Another page of the site leads to the guide. The search says that
// it needs the internet, and works again once it is back. The worker that
// does this can be withdrawn (docs/maintaining.md).
// Usage: node tests/site-offline.js <built site>
// The site must hold its Pagefind index (.github/workflows/pages.yml).
// Needs Playwright's Chromium.
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const { chromium } = require("playwright");
const { serve } = require("./site-server.js");

const root = process.argv[2];
const manual = fs.readFileSync(path.join(__dirname, "../docs/maintaining.md"), "utf8");
const withdrawn = manual.match(/### Withdraw the offline guide\n[^]*?```js\n([^]*?)```/)[1];

(async () => {
  // How many requests still pass, the pages added to the site, and its worker
  let left = Infinity;
  const added = new Set();
  let worker = null;
  const { base, close } = await serve(root, (url, request, response) => {
    if (left-- <= 0) {
      request.socket.destroy();
    } else if (request.headers.range) {
      response.writeHead(206, { "Content-Type": "image/webp", "Content-Range": "bytes 0-1/9" }).end("RI");
    } else if (added.has(url)) {
      response.writeHead(200, { "Content-Type": "text/html" }).end("A new page");
    } else if (worker && url === "/sw.js") {
      response.writeHead(200, { "Content-Type": "text/javascript" }).end(worker);
    } else {
      return false;
    }
    return true;
  });
  const browser = await chromium.launch();
  let problems = 0;
  const problem = (text) => { problems++; console.log(text); };
  for (const folder of ["", "de/"]) {
    const context = await browser.newContext();
    const page = await context.newPage();
    // The copy is complete once nothing was added for two seconds
    const kept = () => page.evaluate(async () => (await (await caches.open("guide")).keys()).map((copy) => copy.url));
    const settled = async () => {
      for (let count = -1, now = 0, end = Date.now() + 60000; count !== now && Date.now() < end; now = (await kept()).length) {
        count = now;
        await page.waitForTimeout(2000);
      }
    };
    // Cut in the middle of the copy, then the next visit
    await page.goto(`${base}/${folder}docs/`);
    await page.waitForFunction(async () => (await (await caches.open("guide")).keys()).length > 15);
    left = 5;
    await page.waitForTimeout(1500);
    left = Infinity;
    const cut = (await kept()).length;
    await page.reload();
    const pages = await page.evaluate(() =>
      [...new Set([...document.querySelectorAll(".doc-nav a")].map((a) => a.href.split("#")[0]))]);
    await settled();
    if ((await kept()).length <= cut) problem(`${folder}docs/: the copy does not go on after a cut`);

    // Each picture in one format, the one the browser takes first
    for (const copy of await kept()) {
      const file = path.join(root, new URL(copy).pathname);
      if (file.endsWith(".webp") && fs.existsSync(file.replace(/webp$/, "avif"))) problem(`${copy}: kept in WebP`);
    }
    // A part of a picture does not replace it
    const picture = (await kept()).find((copy) => copy.includes("/img/guide/"));
    await page.evaluate(async (address) => (await fetch(address, { headers: { Range: "bytes=0-1" } })).text(), picture);
    // A page that the list does not name yet stays, one the site lost goes
    const newer = `/${folder}docs/newer/`;
    added.add(newer);
    await page.evaluate((address) => fetch(address).then((answer) => answer.text()), newer);
    for (const there of [true, false]) {
      if (!there) added.delete(newer);
      await page.reload();
      await settled();
      if ((await kept()).includes(base + newer) !== there) problem(`${newer}: ${there ? "dropped" : "kept"} by mistake`);
    }

    await context.setOffline(true);
    let pictures = 0;
    for (const address of pages) {
      const answer = await page.goto(address).catch(() => null);
      if (!answer) {
        problem(`${address}: no page without the internet`);
        continue;
      }
      const [shown, missing] = await page.evaluate(async () => {
        const all = [...document.querySelectorAll("main img")];
        for (const image of all) image.loading = "eager";
        await Promise.all(all.map((image) => image.decode().catch(() => {})));
        return [all.length, all.filter((image) => !image.naturalWidth).map((image) => image.currentSrc)];
      });
      pictures += shown;
      for (const picture of missing) problem(`${address}: no picture ${picture} without the internet`);
    }
    // Another page leads to the guide, and so does the next one, also once
    // the guide was opened at one of its parts
    const leads = async (away) => {
      await page.goto(`${base}/${folder}${away}`).catch(() => {});
      if (page.url() !== `${base}/${folder}docs/#offline` || !(await page.locator("#offline").isVisible())) {
        problem(`${folder}${away}: without the internet, ${page.url()} in place of the guide`);
      }
    };
    await leads("apps/");
    await leads("install/");
    await context.setOffline(false);
    await page.reload();
    await settled();
    await context.setOffline(true);
    await leads("apps/");
    await leads("install/");
    if (pages.length < 5 || !pictures) problem(`${folder}docs/: ${pages.length} pages and ${pictures} pictures found`);

    // The search: no button without its index, then what it says when the
    // internet goes away once the page is there
    const button = page.locator("[data-search]:not([hidden])");
    const dialog = page.locator("dialog.search");
    if (await button.count()) problem(`${folder}docs/: a search button without its index`);
    await context.setOffline(false);
    await page.reload();
    await button.waitFor();
    await context.setOffline(true);
    await button.click();
    await dialog.locator("input").fill("Wi-Fi");
    await dialog.locator("li.empty").waitFor({ timeout: 15000 })
      .catch(() => problem(`${folder}docs/: the search does not say that it needs the internet`));
    await context.setOffline(false);
    await dialog.locator("input").fill("Wi-Fi ");
    await dialog.locator("li a").first().waitFor({ timeout: 15000 })
      .catch(() => problem(`${folder}docs/: no result once the internet is back`));
    worker = withdrawn;
    await page.reload();
    await page.waitForFunction(async () =>
      !(await navigator.serviceWorker.getRegistrations()).length && !(await caches.keys()).length, null, { timeout: 15000 })
      .catch(() => problem(`${folder}docs/: the worker withdrawn is still there`));
    worker = null;
    console.log(`${folder}docs/: ${pages.length} pages and ${pictures} pictures without the internet`);
    await context.close();
  }
  await browser.close();
  close();
  process.exit(problems ? 1 : 0);
})();
