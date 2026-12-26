// Assembles dist/. `--release` also fails on text the release still has to fill in.
// `--splash` builds only the coming-soon page, with no links into the site or the source.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { fillRelease, render, REPO_URL } from "./docs.mjs";

const site = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const root = path.dirname(site);
const dist = process.env.SITE_DIST || path.join(site, "dist");
const release = process.argv.includes("--release");
const splash = process.argv.includes("--splash");

function gitHead() {
  try {
    return execFileSync("git", ["rev-parse", "HEAD"], { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
  } catch {
    return "main";
  }
}
const commit = process.env.SITE_COMMIT || gitHead();

const DOCS = [
  ["install.md", "/install/", "Install", "Run a ready-made disk, or install from your own NT 4.0 CD."],
  ["indy.md", "/docs/indy/", "Indy", "IP24, R4400. On iris."],
  ["o2.md", "/docs/o2/", "O2", "IP32, R5000 and R10000. On QEMU."],
  ["origin.md", "/docs/origin/", "Origin 200 and 2000", "IP27. On QEMU."],
  ["origin300.md", "/docs/origin300/", "Origin 300 family", "Origin 300, Fuel, Origin 350, Tezro, Onyx 350. On QEMU."],
  ["known-issues.md", "/docs/known-issues/", "Known issues", "Every known fault, by machine."],
  ["README.md", "/about/", "About shoji", "What it is, the licence and the source."],
  ["features.md", "/docs/features/", "Test records", "The test behind each claim."],
].map(([file, url, title, blurb]) => ({ file: `docs/release/${file}`, url, title, blurb }));

const NAV = [
  ["/downloads/", "Download"],
  ["/install/", "Install"],
  ["/screens/", "Screens"],
  ["/docs/", "Docs"],
  [REPO_URL, "GitHub"],
];

// 88x31, drawn by tools/buttons.py
const BUTTONS = [
  ["shoji", "shoji powered", REPO_URL],
  ["nt4", "Made for NT 4.0", "/about/"],
  ["boot-now", "Boot NT now", "/install/"],
  ["get-chd", "Get the disk, .CHD", "/downloads/"],
  ["mipsel", "MIPSEL 4.0, endian checked"],
  ["r4400", "R4400 Indy power"],
  ["1280", "Best viewed at 1280x1024"],
  ["hexdump", "Made with hexdump", REPO_URL],
  ["preview", "Tech preview, under construction", "/docs/known-issues/"],
  ["irixfans", "irix.fans", "https://irix.fans"],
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

// a GIF cannot be paused by CSS, so a reader who asks for less motion gets its first frame
const buttons = BUTTONS.map(([name, alt, href]) => {
  const moving = fs.existsSync(path.join(site, `src/buttons/${name}.gif`));
  const still = `<img src="/buttons/${name}.${moving ? "gif" : "png"}" alt="${escape(alt)}" width="88" height="31">`;
  const img = moving ? `<picture><source media="(prefers-reduced-motion: reduce)" srcset="/buttons/${name}.png">${still}</picture>` : still;
  return `<li>${href ? `<a href="${href}">${img}</a>` : img}</li>`;
}).join("");

function page(url, { title, description, body, home = false }) {
  const nav = NAV.map(([href, label]) => {
    const current = href === url || (href === "/docs/" && url.startsWith("/docs/"));
    return `<li><a href="${href}"${current ? ' aria-current="page"' : ""}>${label}</a></li>`;
  }).join("");
  // the front page's banner is the logo itself
  const brand = home ? "" : `<a class="brand" href="/"><img src="/art/badge.png" alt="shoji home" width="181" height="77"></a>`;
  write(
    url.endsWith("/") ? `${url}index.html` : url,
    `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>${splash ? "shoji: coming soon" : home ? "shoji: Windows NT 4.0 on SGI machines" : `${escape(title)} - shoji`}</title>
<meta name="description" content="${escape(description)}">
<link rel="icon" href="/favicon.ico" sizes="32x32">
<link rel="icon" type="image/png" sizes="16x16" href="/icons/favicon-16.png">
<link rel="icon" type="image/png" sizes="32x32" href="/icons/favicon-32.png">
<link rel="apple-touch-icon" href="/icons/apple-touch-icon.png">
<link rel="stylesheet" href="/style.css">
</head>
<body${home ? ` class="${splash ? "home splash" : "home"}"` : ""}>
${splash ? "" : `<header class="top">${brand}<nav aria-label="Site"><ul>${nav}</ul></nav></header>\n`}<main>
${body}
</main>
<footer>
${splash ? "" : `<ul class="buttons">${buttons}</ul>
<p><img class="lockup" src="/art/flag-lockup.png" alt="shoji powered" width="278" height="80"></p>
`}<p>part of <a href="https://irix.fans">irix.fans</a></p>
${splash ? "" : `<p>Not affiliated with Silicon Graphics, its successors or Microsoft. Windows NT and SGI names are trademarks of their owners.</p>
<p>Built from <code>${commit.slice(0, 12)}</code></p>
`}</footer>
</body>
</html>
`,
  );
}

const screens = JSON.parse(read("screens.json"));
const downloads = JSON.parse(read("downloads.json"));
const names = {
  version: downloads.version,
  qemu: fs.readFileSync(path.join(root, "tools/release/release.toml"), "utf8").match(/^qemu = "([^"]+)"/m)[1],
};
for (const item of [...downloads.disks, ...downloads.archives]) item.name = fillRelease(item.name, names);
const shotUrl = (s) => `/screens/${path.basename(s.file)}`;

function figure(s) {
  return `<figure><a href="${shotUrl(s)}"><img loading="lazy" src="${shotUrl(s)}" alt="${escape(s.caption)}"></a><figcaption><b>${escape(s.title)}.</b> ${escape(s.caption)}</figcaption></figure>`;
}

const size = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(1)} MB` : `${Math.round(n / 1024)} KB`);
const link = (item, label) => (item.url ? `<a href="${item.url}">${escape(label)}</a>` : `<span class="pending">not posted yet</span>`);
const files = (rows) => `<ul class="files">${rows.map(([what, name, get]) => `<li><b>${escape(what)}</b><code>${escape(name)}</code><span>${get}</span></li>`).join("")}</ul>`;

function downloadTables() {
  return {
    DISKS: files(downloads.disks.map((d) => [d.machine, d.name, link(d, "Download")])),
    ARCHIVES: files(downloads.archives.map((a) => [a.what, a.name, link(a, "Download")])),
    PROMS: `<ul class="files proms">${downloads.proms
      .map((p) => `<li><b>${escape(p.for)}</b><code>${escape(p.name)}</code><span>${link(p, size(p.size))}</span></li>`)
      .join("")}</ul>`,
  };
}

fs.rmSync(dist, { recursive: true, force: true });

function copyShared() {
  copy(path.join(site, "src/style.css"), "style.css");
  copy(path.join(site, "src/icons/favicon.ico"), "favicon.ico");
  for (const file of fs.readdirSync(path.join(site, "src/icons"))) copy(path.join(site, "src/icons", file), `icons/${file}`);
  // Wine's MS Sans Serif, converted by tools/ntfont.py
  for (const file of ["wine-sserif-regular.woff2", "wine-sserif-bold.woff2", "LICENSE-wine-sserif"]) copy(path.join(site, "src/fonts", file), `fonts/${file}`);
  for (const [pkg, file] of [
    ["departure-mono", "departure-mono-latin-400-normal.woff2"],
    ["courier-prime", "courier-prime-latin-400-normal.woff2"],
    ["redaction", "redaction-latin-400-normal.woff2"],
    ["redaction", "redaction-latin-400-italic.woff2"],
    ["redaction", "redaction-latin-700-normal.woff2"],
    ["redaction-35", "redaction-35-latin-700-normal.woff2"],
  ]) {
    copy(path.join(site, "node_modules/@fontsource", pkg, "files", file), `fonts/${file}`);
    copy(path.join(site, "node_modules/@fontsource", pkg, "LICENSE"), `fonts/LICENSE-${pkg}`);
  }
}

const fill = (name, values = {}) =>
  read(`src/pages/${name}.html`).replace(/\{\{(\w+)\}\}/g, (_, key) => {
    if (!(key in values)) throw new Error(`${name}.html: unknown {{${key}}}`);
    return values[key];
  });

if (splash) {
  const description = "Windows NT 4.0 on SGI MIPS. Coming soon.";
  // every unknown address is the splash too, served with a 404
  for (const url of ["/", "/404.html"]) page(url, { home: true, description, body: fill("splash") });
  copyShared();
  for (const file of ["badge.png", "hero-indy.webp"]) copy(path.join(site, "src/art", file), `art/${file}`);
  console.log(`built ${dist}, splash only, from ${commit.slice(0, 12)}`);
  process.exit(0);
}

page("/", {
  home: true,
  title: "shoji",
  description: "Windows NT 4.0 for MIPS on SGI machines, in emulation.",
  body: fill("index", {
    SHOT: figure(screens.find((s) => s.title === "Indy: diagnostics") ?? screens[0]),
  }),
});
page("/downloads/", { title: "Downloads", description: "Disk images, release archives and PROM images.", body: fill("downloads", downloadTables()) });
page("/screens/", {
  title: "Screens",
  description: "Windows NT 4.0 running on emulated SGI machines.",
  body: `<section class="screens"><h1>Screens</h1><p>All captured from emulators.</p><div class="gallery">${screens.map(figure).join("")}</div></section>`,
});
const doclist = (names) => `<ul class="doclist">${names.map((n) => DOCS.find((d) => d.file.endsWith(`/${n}.md`))).map((d) => `<li><a href="${d.url}">${d.title}</a><span>${d.blurb}</span></li>`).join("")}</ul>`;
page("/docs/", {
  title: "Docs",
  description: "What works on each machine, and known issues.",
  body: `<section class="sheet"><h1>Docs</h1>
<p>To get NT running, start at <a href="/install/">Install</a>.</p>
<h2>Machines</h2>${doclist(["indy", "o2", "origin", "origin300"])}
<h2>Reference</h2>${doclist(["known-issues", "README"])}</section>`,
});

const pages = new Map(DOCS.map((d) => [d.file, d.url]));
for (const doc of DOCS) {
  const { html, headings, source } = render(doc.file, { root, pages, commit, release: names });
  if (release && /to be filled in|shoji-VERSION|QEMU-VERSION/i.test(source)) throw new Error(`${doc.file}: still has text to fill in`);
  const contents = headings.filter((h) => h.level === 2 || h.level === 3);
  const list = `<ul>${contents.map((h) => `<li class="h${h.level}"><a href="#${h.id}">${escape(h.text)}</a></li>`).join("")}</ul>`;
  // phone and desktop copies: a closed <details> cannot be forced open by CSS
  const toc = contents.length > 2
    ? `<nav class="contents" aria-label="On this page"><p>On this page</p>${list}</nav>
<details class="contents-fold"><summary>On this page</summary><nav aria-label="On this page">${list}</nav></details>`
    : "";
  page(doc.url, {
    title: doc.title,
    description: doc.blurb,
    body: `<div class="docpage"><article class="sheet doc">${doc.url.startsWith("/docs/") ? '<p class="crumb"><a href="/docs/">All docs</a></p>' : ""}<h1>${escape(doc.title)}</h1>${toc}${html.replace(/^<h1[^>]*>.*?<\/h1>\n?/, "")}</article></div>`,
  });
}

page("/404.html", { title: "Page not found", description: "Page not found.", body: fill("404") });

copyShared();
for (const dir of ["art", "buttons"]) {
  for (const file of fs.readdirSync(path.join(site, "src", dir))) copy(path.join(site, "src", dir, file), `${dir}/${file}`);
}
for (const s of screens) copy(path.join(root, s.file), shotUrl(s).slice(1));
console.log(`built ${dist} from ${commit.slice(0, 12)}`);
