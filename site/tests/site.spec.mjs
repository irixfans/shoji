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
