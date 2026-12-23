// The guide's search answers questions asked the way people ask them.
// Usage: node tests/site-search.js <built site> tests/site-search.json
// The site must hold its Pagefind index (.github/workflows/pages.yml). Each
// question names the words, separated by "|", one of which the first
// result's title must hold. Needs Playwright's Chromium.
"use strict";
const fs = require("node:fs");
const { chromium } = require("playwright");
const { serve } = require("./site-server.js");

const [root, list] = process.argv.slice(2);

// The list once it has held the same results for half a second
const settled = async (page) => {
  let last = "";
  let since = Date.now();
  const end = Date.now() + 15000;
  while (Date.now() < end) {
    const now = await page.locator("dialog.search ol").innerHTML();
    if (now !== last) { last = now; since = Date.now(); } else if (now && Date.now() - since >= 500) return;
    await page.waitForTimeout(100);
  }
};

(async () => {
  const questions = JSON.parse(fs.readFileSync(list, "utf8"));
  const { base, close } = await serve(root);
  const browser = await chromium.launch();
  let missed = 0;
  for (const [lang, asked] of Object.entries(questions)) {
    const page = await browser.newPage();
    await page.goto(`${base}/${lang === "en" ? "" : `${lang.toLowerCase()}/`}docs/`);
    await page.locator("[data-search]:not([hidden])").click();
    const input = page.locator("dialog.search input");
    for (const [question, wanted] of asked) {
      await input.fill("");
      await input.fill(question);
      await settled(page);
      const titles = await page.locator("dialog.search ol li strong").allTextContents();
      const first = (titles[0] ?? "").toLowerCase().replaceAll("’", "'");
      if (!wanted.split("|").some((word) => first.includes(word))) {
        missed++;
        console.log(`${lang}: "${question}" finds ${titles.slice(0, 3).map((t) => `"${t}"`).join(", ") || "nothing"}, not a title with "${wanted}"`);
      }
    }
    await page.close();
  }
  await browser.close();
  close();
  const total = Object.values(questions).flat().length;
  console.log(`${total - missed} of ${total} questions find the right part first`);
  process.exit(missed ? 1 : 0);
})();
