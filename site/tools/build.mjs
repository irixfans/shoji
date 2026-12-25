// Assembles dist/. `--release` also fails on text the release still has to fill in.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { render, REPO_URL } from "./docs.mjs";

const site = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const root = path.dirname(site);
const dist = path.join(site, "dist");
const release = process.argv.includes("--release");

function gitHead() {
  try {
    return execFileSync("git", ["rev-parse", "HEAD"], { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
  } catch {
    return "main";
  }
}
const commit = process.env.SITE_COMMIT || gitHead();

const DOCS = [
  ["install-ip22.md", "install-indy", "Install on Indy", "Indy, on iris."],
  ["install-ip32.md", "install-o2", "Install on O2", "O2, on QEMU."],
  ["install-ip27.md", "install-origin", "Install on Origin 200 and 2000", "Origin 200 and 2000, on QEMU."],
  ["install-ip35.md", "install-origin300", "Install on the Origin 300 family", "Origin 300, Fuel, Origin 350, Tezro, Onyx 350."],
  ["README.md", "release-guide", "Release guide", "What ships, what you supply, how to make the CD."],
  ["features.md", "features", "What works", "Every machine and feature, with the test behind it."],
  ["known-issues.md", "known-issues", "Known issues", "Read this first."],
].map(([file, name, title, blurb]) => ({ file: `docs/release/${file}`, url: `/docs/${name}/`, title, blurb }));

const NAV = [
  ["/", "Home"],
  ["/start/", "Get started"],
  ["/downloads/", "Downloads"],
  ["/screens/", "Screens"],
  ["/docs/", "Documentation"],
  [REPO_URL, "Source"],
];

const escape = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const read = (file) => fs.readFileSync(path.join(site, file), "utf8");

function write(file, data) {
  const to = path.join(dist, file);
  fs.mkdirSync(path.dirname(to), { recursive: true });
  fs.writeFileSync(to, data);
}

function copy(from, to) {
  fs.mkdirSync(path.dirname(path.join(dist, to)), { recursive: true });
  fs.copyFileSync(from, path.join(dist, to));
}

function win(title, body, cls = "") {
  return `<div class="win ${cls}"><div class="bar"><span>${escape(title)}</span><i class="min"></i><i class="max"></i><i class="cls"></i></div><div class="body">${body}</div></div>`;
}

function page(url, { title, description, body, contents = "", home = false }) {
  const nav = NAV.map(([href, label]) => {
    const current = href === url || (href === "/docs/" && url.startsWith("/docs/"));
    return `<li><a href="${href}"${current ? ' aria-current="page"' : ""}>${label}</a></li>`;
  }).join("");
  const banner = home
    ? ""
    : `<header class="banner"><a href="/"><img src="/art/badge.png" alt="shoji" width="181" height="77"></a><h1>${escape(title)}</h1></header>`;
  write(
    url.endsWith("/") ? `${url}index.html` : url,
    `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>${home ? "shoji: Windows NT 4.0 on SGI machines" : `${escape(title)} - shoji`}</title>
<meta name="description" content="${escape(description)}">
<link rel="icon" href="/art/badge.png">
<link rel="stylesheet" href="/style.css">
</head>
<body>
<div class="side">
<nav class="panel" aria-label="Site"><p>Toolchest</p><ul>${nav}</ul></nav>
${contents}</div>
<main>
${banner}
${body}
<footer>
<img src="/art/flag-lockup.png" alt="shoji powered" width="278" height="80">
<ul class="badges"><li>Little endian <b>MIPSEL</b></li><li>Made for <b>NT 4.0</b></li><li>Best viewed at <b>1280 x 1024</b></li></ul>
<p><a href="${REPO_URL}">shoji on GitHub</a> &middot; BSD 3-Clause &middot; part of <a href="https://irix.fans">irix.fans</a></p>
<p>Not affiliated with Silicon Graphics, its successors or Microsoft. Windows NT and SGI names are trademarks of their owners.</p>
<p class="build">Built from <code>${commit.slice(0, 12)}</code></p>
</footer>
</main>
</body>
</html>
`,
  );
}

const screens = JSON.parse(read("screens.json"));
const downloads = JSON.parse(read("downloads.json"));
const shotUrl = (s) => `/screens/${path.basename(s.file)}`;

function figure(s) {
  return win(
    s.title,
    `<figure><a href="${shotUrl(s)}"><img loading="lazy" src="${shotUrl(s)}" alt="${escape(s.caption)}"></a><figcaption>${escape(s.caption)}</figcaption></figure>`,
  );
}

const size = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(1)} MB` : `${Math.round(n / 1024)} KB`);
const link = (item, label) => (item.url ? `<a href="${item.url}">${escape(label)}</a>` : `<span class="pending">not posted yet</span>`);

function downloadTables() {
  const row = (cells) => `<tr>${cells.map(([label, html]) => `<td data-label="${label}">${html}</td>`).join("")}</tr>`;
  const table = (heads, rows) =>
    `<div class="table list"><table><thead><tr>${heads.map((h) => `<th>${h}</th>`).join("")}</tr></thead><tbody>${rows.join("")}</tbody></table></div>`;
  return {
    DISKS: table(["Machine", "File", "Download"], downloads.disks.map((d) => row([["Machine", d.machine], ["File", `<code>${d.name}</code>`], ["Download", link(d, "CHD")]]))),
    ARCHIVES: table(["File", "What it is", "Download"], downloads.archives.map((a) => row([["File", `<code>${a.name}</code>`], ["What it is", escape(a.what)], ["Download", link(a, "GitHub")]]))),
    PROMS: table(["Image", "For", "Size", "SHA-256"], downloads.proms.map((p) => row([["Image", link(p, p.name)], ["For", escape(p.for)], ["Size", size(p.size)], ["SHA-256", `<code>${p.sha256}</code>`]]))),
  };
}

fs.rmSync(dist, { recursive: true, force: true });

const fill = (name, values = {}) =>
  read(`src/pages/${name}.html`).replace(/\{\{(\w+)\}\}/g, (_, key) => {
    if (!(key in values)) throw new Error(`${name}.html: unknown {{${key}}}`);
    return values[key];
  });

page("/", {
  home: true,
  title: "shoji",
  description: "Windows NT 4.0 for MIPS on SGI machines, in emulation.",
  body: fill("index", { SHOT: figure(screens[0]) }),
});
page("/start/", { title: "Get started", description: "Boot Windows NT 4.0 on an emulated SGI machine.", body: fill("start") });
page("/downloads/", { title: "Downloads", description: "Disk images, release archives and PROM images.", body: fill("downloads", downloadTables()) });
page("/screens/", {
  title: "Screens",
  description: "Windows NT 4.0 running on emulated SGI machines.",
  body: `<section class="screens"><p>All captured from emulators.</p><div class="gallery">${screens.map(figure).join("")}</div></section>`,
});
page("/docs/", {
  title: "Documentation",
  description: "Install guides, what works and known issues.",
  body: `<section class="sheet"><ul class="doclist">${DOCS.map((d) => `<li><a href="${d.url}">${d.title}</a><span>${d.blurb}</span></li>`).join("")}</ul></section>`,
});

const pages = new Map(DOCS.map((d) => [d.file, d.url]));
for (const doc of DOCS) {
  const { html, headings, source } = render(doc.file, { root, pages, commit });
  if (release && /to be filled in/i.test(source)) throw new Error(`${doc.file}: still has "to be filled in"`);
  const contents = headings.filter((h) => h.level === 2);
  const note = doc.url.includes("install-")
    ? `<p class="note">Paths such as <code>bin/sgimkiso</code> are inside the release archive. There are also <a href="/downloads/">ready-made disk images</a>.</p>`
    : "";
  page(doc.url, {
    title: doc.title,
    description: doc.blurb,
    contents: contents.length
      ? `<nav class="panel contents" aria-label="On this page"><p>On this page</p><ul>${contents.map((h) => `<li><a href="#${h.id}">${escape(h.text)}</a></li>`).join("")}</ul></nav>`
      : "",
    // the banner already carries the title
    body: `<article class="sheet doc">${note}${html.replace(/^<h1[^>]*>.*?<\/h1>\n?/, "")}</article>`,
  });
}

page("/404.html", { title: "Page not found", description: "Page not found.", body: fill("404") });

copy(path.join(site, "src/style.css"), "style.css");
for (const file of fs.readdirSync(path.join(site, "src/art"))) copy(path.join(site, "src/art", file), `art/${file}`);
for (const s of screens) copy(path.join(root, s.file), shotUrl(s).slice(1));
for (const [pkg, file] of [
  ["@fontsource-variable/archivo", "archivo-latin-wdth-normal.woff2"],
  ["@fontsource-variable/archivo", "archivo-latin-wdth-italic.woff2"],
  ["@fontsource-variable/source-serif-4", "source-serif-4-latin-wght-normal.woff2"],
  ["@fontsource/ibm-plex-mono", "ibm-plex-mono-latin-400-normal.woff2"],
]) {
  copy(path.join(site, "node_modules", pkg, "files", file), `fonts/${file}`);
  copy(path.join(site, "node_modules", pkg, "LICENSE"), `fonts/LICENSE-${pkg.split("/")[1]}`);
}
console.log(`built ${dist} from ${commit.slice(0, 12)}`);
