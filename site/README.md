# shoji.irix.fans

A static site. The install page and machine pages are rendered from [docs/release](../docs/release) at build time.

```sh
npm ci && npm run build      # writes dist/
npm test                     # link rewriting
npx playwright test          # pages, links, phone width; needs Playwright's browsers
```

`npm run build:splash` writes only the coming-soon page, which is what the `site` workflow deploys until launch.

A broken link or anchor in the rendered docs fails the build. `npm run build -- --release` also fails while the docs still say "to be filled in".

- `downloads.json`: an entry with `"url": null` shows as not posted yet. Fill in URL, size and SHA-256 when a release is cut.
- `screens.json`: screenshots, copied from the notebooks. The first one is on the front page, which also uses `o2-nt-desktop.png`.
- `src/art`: the logo and flag from `tools/art.py`, and the pixel-art machine renders (4:3; the hero has 4px pixels, the cards 3px, and the style shows them only at whole multiples). `tools/shoji_art` on the `shoji-art` branch of hinv-archive draws them: `render.sh` makes the Blender passes, `style.py` the images.
- `src/buttons`: the 88x31 footer buttons, drawn by `uv run tools/buttons.py`: a PNG each, and a GIF for the animated ones.
- `src/icons`: the favicon, the logo's S on a lattice, drawn by `uv run tools/icons.py`.
- Fonts: Redaction (text), Redaction 35 (headings), Courier Prime (code) and Departure Mono (footer and labels), all OFL,, copied into `dist/fonts` with their licences.
- The NT chrome uses Wine's redrawing of MS Sans Serif (LGPL), made into web fonts by `uv run tools/ntfont.py`.
