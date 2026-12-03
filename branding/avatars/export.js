// Render SVGs to 512x512 PNGs (Playwright), on a transparent background.
// Usage: node export.js svg ../../system_files/usr/share/pixmaps/faces
const {chromium} = require('playwright');
const fs = require('fs'), path = require('path');
(async () => {
    const [src, out] = process.argv.slice(2);
    fs.mkdirSync(out, {recursive: true});
    const browser = await chromium.launch();
    const page = await browser.newPage({viewport: {width: 512, height: 512}});
    for (const f of fs.readdirSync(src).filter(f => f.endsWith('.svg')).sort()) {
        const svg = fs.readFileSync(path.join(src, f), 'utf8')
            .replace('width="256" height="256"', 'width="512" height="512"');
        await page.setContent(`<body style="margin:0;background:transparent">${svg}</body>`);
        await page.screenshot({path: path.join(out, f.replace('.svg', '.png')),
                               clip: {x: 0, y: 0, width: 512, height: 512}, omitBackground: true});
    }
    await browser.close();
})();
