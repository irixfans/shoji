# shoji.irix.fans

A static site. The install guides and feature pages are rendered from [docs/release](../docs/release) at build time.

```sh
npm ci && npm run build      # writes dist/
npm test                     # link rewriting
npx playwright test          # pages, links, phone width; needs Playwright's browsers
```

A broken link or anchor in the rendered docs fails the build. `npm run build -- --release` also fails while the docs still say "to be filled in".

- `downloads.json`: an entry with `"url": null` shows as not posted yet. Fill in URL, size and SHA-256 when a release is cut.
- `screens.json`: screenshots, copied from the notebooks. The first one is on the front page, which also uses `o2-nt-desktop.png`.
- `src/art`: made by `tools/art.py` from the `shojiart` examples and renders of the machine models.
