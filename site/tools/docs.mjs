// Renders docs/release markdown, turning its relative links into site or GitHub links.
import fs from "node:fs";
import path from "node:path";
import MarkdownIt from "markdown-it";

export const REPO_URL = "https://github.com/jamesbraid/shoji";

const md = new MarkdownIt({ html: false, linkify: false });

export function slug(text) {
  return text.trim().toLowerCase().replace(/[^\p{L}\p{N}\s_-]/gu, "").replace(/\s/g, "-");
}

export function headings(source) {
  const seen = new Map();
  const tokens = md.parse(source, {});
  return tokens.flatMap((token, i) => {
    if (token.type !== "heading_open") return [];
    const text = tokens[i + 1].children.map((c) => c.content).join("");
    const base = slug(text);
    const n = seen.get(base) ?? 0;
    seen.set(base, n + 1);
    return [{ level: Number(token.tag[1]), text, id: n ? `${base}-${n}` : base }];
  });
}

// `file` and the keys of `pages` are repository-relative paths.
export function rewriteLink(href, file, { root, pages, commit }) {
  if (/^[a-z]+:/i.test(href)) return href;
  const [target, anchor] = href.split("#");
  const rel = target ? path.posix.normalize(path.posix.join(path.posix.dirname(file), target)) : file;
  const full = path.join(root, rel);
  if (rel.startsWith("..") || !fs.existsSync(full)) throw new Error(`${file}: broken link ${href}`);
  if (anchor && rel.endsWith(".md") && !headings(fs.readFileSync(full, "utf8")).some((h) => h.id === anchor)) {
    throw new Error(`${file}: no anchor ${href}`);
  }
  const hash = anchor ? `#${anchor}` : "";
  if (pages.has(rel)) return pages.get(rel) + hash;
  const kind = fs.statSync(full).isDirectory() ? "tree" : "blob";
  return `${REPO_URL}/${kind}/${commit}/${rel}${hash}`;
}

export function render(file, options) {
  const source = fs.readFileSync(path.join(options.root, file), "utf8").replace(/<!--[\s\S]*?-->\n?/g, "");
  const tokens = md.parse(source, {});
  const ids = headings(source);
  let heading = 0;
  let labels = [];
  let column = 0;
  for (const [i, token] of tokens.entries()) {
    if (token.type === "heading_open") token.attrSet("id", ids[heading++].id);
    // cells carry their column's name so a phone can stack them
    if (token.type === "thead_open") labels = [];
    if (token.type === "th_open") labels.push(tokens[i + 1].content);
    if (token.type === "tr_open") column = 0;
    if (token.type === "td_open") token.attrSet("data-label", labels[column++] ?? "");
    for (const child of token.children ?? []) {
      if (child.type === "link_open") child.attrSet("href", rewriteLink(child.attrGet("href"), file, options));
    }
  }
  const html = md.renderer
    .render(tokens, md.options, {})
    .replaceAll("<table>", '<div class="table"><table>')
    .replaceAll("</table>", "</table></div>");
  return { html, headings: ids, source };
}
