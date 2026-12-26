import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const site = path.dirname(path.dirname(fileURLToPath(import.meta.url)));

test("the splash shows the logo, hero and line, and a footer of only irix.fans", (t) => {
  const dist = path.join(site, "test-results/splash");
  t.after(() => fs.rmSync(dist, { recursive: true, force: true }));
  execFileSync("node", [path.join(site, "tools/build.mjs"), "--splash"], { env: { ...process.env, SITE_DIST: dist } });

  const files = fs.readdirSync(dist, { recursive: true });
  assert.deepEqual(files.filter((f) => f.endsWith(".html")).sort(), ["404.html", "index.html"]);
  const html = fs.readFileSync(path.join(dist, "index.html"), "utf8");
  for (const want of ["/art/badge.png", "/art/hero-indy.webp", "Windows NT 4.0 on SGI MIPS.<br>Coming soon."]) {
    assert.ok(html.includes(want), want);
  }
  assert.doesNotMatch(html, /github|<nav|buttons|lockup|affiliated|trademark/i);
  assert.match(html, /<footer>\s*<p>part of <a href="https:\/\/irix\.fans">irix\.fans<\/a><\/p>\s*<\/footer>/);
  assert.ok(!fs.existsSync(path.join(dist, "buttons")));
  const links = [...html.matchAll(/<a\s[^>]*href="([^"]*)"/g)].map((m) => m[1]);
  assert.deepEqual([...new Set(links)], ["https://irix.fans"]);
  for (const [, file] of html.matchAll(/(?:src|srcset|<link [^>]*href)="\/([^"]+)"/g)) {
    assert.ok(fs.existsSync(path.join(dist, file)), file);
  }
});
