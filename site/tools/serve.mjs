// Serves dist/ for the browser tests, with the 404 page Workers would send.
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const dist = fileURLToPath(new URL("../dist", import.meta.url));
const types = { ".html": "text/html; charset=utf-8", ".css": "text/css", ".png": "image/png", ".gif": "image/gif", ".webp": "image/webp", ".woff2": "font/woff2" };

http
  .createServer((req, res) => {
    let file = path.join(dist, path.normalize(decodeURIComponent(new URL(req.url, "http://x").pathname)));
    if (fs.existsSync(file) && fs.statSync(file).isDirectory()) file = path.join(file, "index.html");
    const found = fs.existsSync(file);
    if (!found) file = path.join(dist, "404.html");
    res.writeHead(found ? 200 : 404, { "content-type": types[path.extname(file)] ?? "application/octet-stream" });
    res.end(fs.readFileSync(file));
  })
  .listen(Number(process.argv[2] ?? 4323), "127.0.0.1");
