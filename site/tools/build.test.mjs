import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { fillRelease, render, rewriteLink } from "./docs.mjs";

const root = fs.mkdtempSync(path.join(os.tmpdir(), "site-"));
fs.mkdirSync(path.join(root, "docs/release"), { recursive: true });
fs.writeFileSync(path.join(root, "docs/release/a.md"), "# A\n\n## Make the CD\n\n<!-- x -->\n| K | V |\n|---|---|\n| [b](b.md#two-words) | 1 |\n");
fs.writeFileSync(path.join(root, "docs/release/b.md"), "## Two words\n");
fs.writeFileSync(path.join(root, "LICENSE"), "");
const options = { root, commit: "abc", pages: new Map([["docs/release/b.md", "/docs/b/"]]) };
const link = (href) => rewriteLink(href, "docs/release/a.md", options);

test("links between rendered pages stay on the site", () => {
  assert.equal(link("b.md#two-words"), "/docs/b/#two-words");
});

test("other files link to the built commit on GitHub", () => {
  assert.equal(link("../../LICENSE"), "https://github.com/irixfans/shoji/blob/abc/LICENSE");
});

test("a missing file or anchor fails the build", () => {
  assert.throws(() => link("missing.md"), /broken link/);
  assert.throws(() => link("b.md#nope"), /no anchor/);
});

test("tables scroll in their own box and comments are dropped", () => {
  const { html } = render("docs/release/a.md", options);
  assert.match(html, /<div class="table" [^>]*><table>/);
  assert.doesNotMatch(html, /x --/);
});

test("release names replace the placeholders", () => {
  const text = fillRelease("`shoji-VERSION-ip35.tar.gz` and `sgi-origami-QEMU-VERSION`", { version: "0.1.0", qemu: "11.1.90-19" });
  assert.equal(text, "`shoji-0.1.0-ip35.tar.gz` and `sgi-origami-11.1.90-19`");
});

test("every download is pending or has a size and a sha256", () => {
  const here = path.dirname(fileURLToPath(import.meta.url));
  const data = JSON.parse(fs.readFileSync(path.join(here, "../downloads.json"), "utf8"));
  for (const item of [...data.disks, ...data.archives, ...data.proms]) {
    if (item.url === null) continue;
    assert.match(item.sha256, /^[0-9a-f]{64}$/, item.url);
    assert.ok(item.size > 0, item.url);
  }
});
