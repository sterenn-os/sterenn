// The website's pages keep to the accessibility rules a program can check:
// contrast of the texts, names of the pictures and buttons, order of the
// titles... by day and by night. A page of each kind, one in another
// language and one on a phone. None writes an error in the browser's console.
// Usage: node tests/site-axe.js <built site>
// The site must hold its Pagefind index (.github/workflows/pages.yml).
// Needs Playwright's Chromium and axe-core (.github/playwright).
"use strict";
const { chromium } = require("playwright");
const { serve } = require("./site-server.js");

const PAGES = ["", "why/", "install/", "apps/", "screenshots/", "legal/", "docs/", "docs/parental/", "docs/privacy/", "404.html", "pl/"];
const COMPUTER = { width: 1280, height: 900 };
const PHONE = { width: 390, height: 844 };
const RULES = { runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"] };

(async () => {
  const { base, close } = await serve(process.argv[2]);
  const browser = await chromium.launch();
  let problems = 0;
  const check = async (colorScheme, viewport, address) => {
    const page = await browser.newPage({ colorScheme, viewport, reducedMotion: "reduce" });
    const where = `/${address} (${colorScheme}${viewport === PHONE ? ", phone" : ""})`;
    page.on("console", (message) => {
      if (message.type() !== "error") return;
      problems++;
      console.log(`${where}: in the console, ${message.text()} ${message.location().url}`);
    });
    page.on("pageerror", (error) => {
      problems++;
      console.log(`${where}: ${error}`);
    });
    const answer = await page.goto(`${base}/${address}`);
    if (!answer.ok()) {
      problems++;
      console.log(`${where}: no such page`);
    }
    await page.addScriptTag({ path: require.resolve("axe-core/axe.min.js") });
    const { violations } = await page.evaluate((rules) => window.axe.run(rules), RULES);
    for (const { id, help, nodes } of violations) {
      problems++;
      console.log(`${where}: ${id}, ${help}: ${nodes.length} time(s)`);
      for (const node of nodes.slice(0, 3)) {
        console.log(`  ${node.target.join(" ")}: ${node.failureSummary.split("\n").at(-1).trim()}`);
      }
    }
    await page.close();
  };
  // Four pages at a time
  const looks = ["light", "dark"].flatMap((scheme) => [
    ...PAGES.map((address) => [scheme, COMPUTER, address]), [scheme, PHONE, ""], [scheme, PHONE, "docs/parental/"]]);
  await Promise.all([1, 2, 3, 4].map(async () => {
    while (looks.length) await check(...looks.shift());
  }));
  await browser.close();
  close();
  console.log(`site accessibility: ${PAGES.length} pages, ${problems} problem(s) found`);
  process.exit(problems ? 1 : 0);
})();
