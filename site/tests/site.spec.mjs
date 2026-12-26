import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";

const dist = fileURLToPath(new URL("../dist", import.meta.url));
const pages = fs
  .readdirSync(dist, { recursive: true })
  .filter((f) => f.endsWith("index.html"))
  .map((f) => `/${path.posix.dirname(f)}/`.replace("/./", "/"));

test("the build has every page", () => {
  expect(pages.length).toBeGreaterThanOrEqual(12);
});

for (const url of pages) {
  test(`${url} loads, fits the screen and links resolve`, async ({ page, baseURL, request }) => {
    const problems = [];
    page.on("pageerror", (e) => problems.push(e.message));
    page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
    page.on("request", (r) => r.url().startsWith(baseURL) || problems.push(`third-party request ${r.url()}`));
    expect((await page.goto(url)).status()).toBe(200);
    // lazy images only load once scrolled to
    await page.evaluate(async () => {
      for (const img of document.images) {
        img.loading = "eager";
        await img.decode();
      }
      await document.fonts.ready;
    });
    expect(problems).toEqual([]);

    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(overflow).toBeLessThanOrEqual(0);

    const hrefs = await page.$$eval("a[href]", (as) => as.map((a) => a.href));
    for (const href of new Set(hrefs.filter((h) => h.startsWith(baseURL)))) {
      const target = new URL(href);
      const response = await request.get(target.pathname);
      expect(response.status(), href).toBe(200);
      if (target.hash) {
        expect(await response.text(), href).toContain(`id="${decodeURIComponent(target.hash.slice(1))}"`);
      }
    }
  });
}

test("an unknown address gets the 404 page", async ({ page }) => {
  expect((await page.goto("/nothing-here")).status()).toBe(404);
  await expect(page.getByRole("heading", { name: "Page not found" })).toBeVisible();
});

// Below 1100px the contents list was hidden, so long pages had no sub-navigation at all.
test("a long page's contents links show and scroll at every width", async ({ page }) => {
  await page.goto("/install/");
  const contents = page.getByRole("navigation", { name: "On this page" });
  const summary = page.locator("summary", { hasText: "On this page" });
  if (await summary.isVisible()) await summary.click();
  const link = contents.getByRole("link").nth(2);
  await expect(link).toBeVisible({ timeout: 2000 });
  const id = (await link.getAttribute("href")).slice(1);
  await link.click();
  await expect(page.locator(`[id="${id}"]`)).toBeInViewport();
});

test("the top nav reaches each section", async ({ page }) => {
  for (const [name, path] of [["Download", "/downloads/"], ["Install", "/install/"], ["Screens", "/screens/"], ["Docs", "/docs/"]]) {
    await page.goto("/");
    await page.getByRole("navigation", { name: "Site" }).getByRole("link", { name, exact: true }).click();
    await expect(page).toHaveURL(new RegExp(`${path}$`));
  }
});

test("the footer buttons are 88x31 images", async ({ page }) => {
  await page.goto("/");
  const sizes = await page.$$eval(".buttons img", (imgs) => imgs.map((i) => (i.loading = "eager", [i.naturalWidth, i.naturalHeight].join("x"))));
  expect(sizes.length).toBeGreaterThanOrEqual(6);
  expect(new Set(sizes)).toEqual(new Set(["88x31"]));
});

test("a reader who asks for less motion gets still buttons", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  const sources = await page.$$eval(".buttons img", (imgs) => imgs.map((i) => ((i.loading = "eager"), i.currentSrc || i.src)));
  expect(sources.filter((s) => s.endsWith(".gif"))).toEqual([]);
});

test("the NT chrome is set in the 8pt system face", async ({ page }) => {
  await page.goto("/");
  const key = page.getByRole("link", { name: "Download a disk" });
  await expect(key).toHaveCSS("font-family", /Wine Sans Serif/);
  expect(await page.evaluate(() => document.fonts.ready.then(() => document.fonts.check("13px 'Wine Sans Serif'")))).toBe(true);
});

test("the icons the head names are served", async ({ page, request }) => {
  await page.goto("/");
  const hrefs = await page.$$eval('link[rel="icon"],link[rel="apple-touch-icon"]', (ls) => ls.map((l) => l.getAttribute("href")));
  expect(hrefs.length).toBe(4);
  for (const href of hrefs) expect((await request.get(href)).status(), href).toBe(200);
});

// pixel art shimmers at a fractional scale
test("the renders are shown at whole multiples of their own pixel", async ({ page }) => {
  await page.goto("/");
  const widths = (sel) => page.$$eval(sel, (imgs) => imgs.map((i) => i.getBoundingClientRect().width));
  expect([444, 888]).toContain((await widths(".scene img"))[0]);
  expect(new Set(await widths(".stage img"))).toEqual(new Set([200]));
});
