// Screenshots of every card page `examples/card-gallery.rs` wrote
// (specs/035 research.md R11, contracts/screenshots.md), run by
// `make screenshots` in the pinned Playwright image:
//
//   node shoot.mjs <pages dir> <out dir>
//
// Each `<connector>/<card>[-<state>].html` becomes
// `<out>/<connector>/<card>[-<state>]-<desktop|mobile>-<light|dark>.png`,
// a shot of `#card` alone; any other file under <out> is removed. One
// Chromium, everything fixed that could vary: widths, scale, scheme,
// locale, time zone, clock and motion.

import { chromium } from "playwright";
import { readdir, mkdir, writeFile, rm, rmdir } from "node:fs/promises";
import { join, relative, dirname, resolve, sep } from "node:path";
import { pathToFileURL } from "node:url";

// The fixtures' "now": `card::fixtures::NOW`.
const NOW = new Date("2026-01-15T09:00:00Z");
const WIDTHS = { desktop: 720, mobile: 358 };
const SCHEMES = ["light", "dark"];

async function files(dir) {
  const out = [];
  let entries;
  try {
    entries = await readdir(dir, { withFileTypes: true });
  } catch (e) {
    if (e.code === "ENOENT") return out;
    throw e;
  }
  for (const e of entries) {
    const p = join(dir, e.name);
    if (e.isDirectory()) out.push(...(await files(p)));
    else out.push(p);
  }
  return out.sort();
}

async function main() {
  const [pagesArg, outArg] = process.argv.slice(2);
  if (!pagesArg || !outArg) {
    console.error("usage: node shoot.mjs <pages dir> <out dir>");
    process.exit(2);
  }
  const pages = resolve(pagesArg);
  const out = resolve(outArg);
  const html = (await files(pages)).filter((f) => f.endsWith(".html"));
  const wanted = new Set();

  const browser = await chromium.launch();
  try {
    for (const [width, px] of Object.entries(WIDTHS)) {
      for (const scheme of SCHEMES) {
        const context = await browser.newContext({
          viewport: { width: px, height: 800 },
          deviceScaleFactor: 2,
          colorScheme: scheme,
          locale: "en-GB",
          timezoneId: "UTC",
          reducedMotion: "reduce",
          offline: true,
        });
        await context.clock.setFixedTime(NOW);
        const page = await context.newPage();
        for (const file of html) {
          const stem = relative(pages, file).slice(0, -".html".length).split(sep).join("/");
          const target = join(out, `${stem}-${width}-${scheme}.png`);
          wanted.add(target);
          await page.goto(pathToFileURL(file).href, { waitUntil: "load" });
          await page.evaluate(() => document.fonts.ready);
          const png = await page.locator("#card").screenshot({
            animations: "disabled",
            caret: "hide",
            scale: "device",
          });
          await mkdir(dirname(target), { recursive: true });
          await writeFile(target, png);
        }
        await context.close();
      }
    }
  } finally {
    await browser.close();
  }

  // The folder holds exactly these files (contracts/screenshots.md).
  let removed = 0;
  for (const f of await files(out)) {
    if (!wanted.has(f)) {
      await rm(f);
      removed++;
    }
  }
  await prune(out);
  console.log(`card-gallery: ${wanted.size} screenshots of ${html.length} cards, ${removed} old files removed`);
}

// Removes empty folders under `dir`, keeping `dir` itself.
async function prune(dir, top = true) {
  let entries;
  try {
    entries = await readdir(dir, { withFileTypes: true });
  } catch (e) {
    if (e.code === "ENOENT") return;
    throw e;
  }
  for (const e of entries) {
    if (e.isDirectory()) await prune(join(dir, e.name), false);
  }
  if (!top && (await readdir(dir)).length === 0) await rmdir(dir);
}

await main();
