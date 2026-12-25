// Serves a built site on this computer, for the tests that open it in a
// browser (site-search.js, site-offline.js).
"use strict";
const fs = require("node:fs");
const http = require("node:http");
const path = require("node:path");

const types = {
  ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json",
  ".wasm": "application/wasm", ".svg": "image/svg+xml", ".webp": "image/webp", ".avif": "image/avif",
};

/** Starts serving the folder: its address, and the function that ends it.
 *  `other` can answer an address in its place, it then returns true. */
exports.serve = async (root, other = () => false) => {
  const server = http.createServer((request, response) => {
    const url = decodeURIComponent(new URL(request.url, "http://localhost").pathname);
    if (other(url, request, response)) return;
    // A normalized absolute path cannot climb above the site's folder
    let file = path.join(path.resolve(root), path.normalize(url));
    if (fs.existsSync(file) && fs.statSync(file).isDirectory()) file = path.join(file, "index.html");
    fs.readFile(file, (error, body) => {
      response.writeHead(error ? 404 : 200, { "Content-Type": types[path.extname(file)] ?? "application/octet-stream" });
      response.end(error ? "" : body);
    });
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return { base: `http://127.0.0.1:${server.address().port}`, close: () => server.close() };
};
