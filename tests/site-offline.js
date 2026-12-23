// The guide stays readable without the internet: its pages and all their
// pictures, once one page was open. The search says that it needs the
// internet, and works again once it is back.
// Usage: node tests/site-offline.js <built site>
// The site must hold its Pagefind index (.github/workflows/pages.yml).
// Needs Playwright's Chromium.
"use strict";
const { chromium } = require("playwright");
const { serve } = require("./site-server.js");

(async () => {
  const { base, close } = await serve(process.argv[2]);
  const browser = await chromium.launch();
  let problems = 0;
  const problem = (text) => { problems++; console.log(text); };
  for (const folder of ["", "de/"]) {
    const context = await browser.newContext();
    const page = await context.newPage();
    await page.goto(`${base}/${folder}docs/`);
    const pages = await page.evaluate(() =>
      [...new Set([...document.querySelectorAll(".doc-nav a")].map((a) => a.href.split("#")[0]))]);
    // The copy is complete once nothing was added for two seconds
    const kept = () => page.evaluate(async () => (await (await caches.open("guide")).keys()).length);
    for (let count = -1, now = 0, end = Date.now() + 60000; count !== now && Date.now() < end; now = await kept()) {
      count = now;
      await page.waitForTimeout(2000);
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
    console.log(`${folder}docs/: ${pages.length} pages and ${pictures} pictures without the internet`);
    await context.close();
  }
  await browser.close();
  close();
  process.exit(problems ? 1 : 0);
})();
