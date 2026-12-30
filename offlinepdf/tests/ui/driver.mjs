// Starts the real app with its own data folder and attaches Playwright to its WebView2.
import { spawn } from "node:child_process";
import { mkdirSync, rmSync, copyFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";

const here = path.dirname(fileURLToPath(import.meta.url));
export const root = path.resolve(here, "../..");
export const fixtures = path.resolve(root, "../benchmark/fixtures");
export const scratch = path.resolve(root, "../.dev/tmp/ui");
export const exe = process.env.OFFLINEPDF_EXE ?? path.resolve(root, "../.dev/target/release/offlinepdf.exe");
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export async function launch({ name, port, args = [], keepData = false }) {
  const dir = path.join(scratch, name);
  if (!keepData) rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  mkdirSync(path.join(dir, "files"), { recursive: true });
  const t0 = performance.now();
  const proc = spawn(exe, args, { env: { ...process.env, OFFLINEPDF_DATA: path.join(dir, "data"), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} ${process.env.EXTRA_ARGS ?? ""}` }, stdio: "inherit" });
  let browser;
  for (let i = 0; !browser; i++) {
    try { browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`); } catch (e) { if (i > 100 || proc.exitCode !== null) throw e; await sleep(100); }
  }
  let page;
  while (!(page = browser.contexts()[0]?.pages().find((p) => p.url().includes("tauri.localhost")))) await sleep(50);
  const errors = [];
  page.setDefaultTimeout(8000);
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  await page.waitForFunction(() => window.offlinepdf?.state().ready, null, { timeout: 20000 });
  const app = {
    page, proc, dir, errors, startMs: performance.now() - t0,
    file: (n, as = n) => { const to = path.join(dir, "files", as); copyFileSync(path.join(fixtures, n), to); return to; },
    open: (p) => page.evaluate((p) => window.offlinepdf.open(p), p),
    state: () => page.evaluate(() => window.offlinepdf.state()),
    tab: () => page.evaluate(() => { const s = window.offlinepdf.state(); return s.tabs.find((t) => t.id === s.active); }),
    invoke: (c, a) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [c, a]),
    /** Answers the next native file dialogs from the test instead of showing them. */
    answer: (...v) => page.evaluate((v) => {
      window.__answers = [...v];
      if (window.__fetch) return;
      window.__fetch = window.fetch;
      window.fetch = (u, o) => (decodeURIComponent(String(u)).includes("plugin:dialog|") && window.__answers.length
        ? Promise.resolve(new Response(JSON.stringify(window.__answers.shift()), { headers: { "Content-Type": "application/json", "Tauri-Response": "ok" } }))
        : window.__fetch(u, o));
    }, v),
    /** Catches copied text inside the page, so tests never touch the real clipboard. */
    catchCopies: () => page.evaluate(() => { Object.defineProperty(navigator.clipboard, "writeText", { configurable: true, value: async (t) => void (window.__copied = t) }); }),
    copied: () => page.evaluate(() => window.__copied ?? null),
    painted: (i = 0) => page.waitForFunction((i) => { const c = document.querySelector(`.page[data-index="${i}"] canvas`); return c && c.width > 50 && c.closest(".page").dataset.ready !== undefined; }, i, { timeout: 15000 }),
    shot: (n) => page.screenshot({ path: path.join(scratch, `${n}.png`) }),
    close: async () => { await browser.close().catch(() => {}); proc.kill(); await sleep(300); },
  };
  return app;
}
export const checks = [];
export async function check(name, f) {
  const t = performance.now();
  try {
    let timer;
    await Promise.race([f(), new Promise((_, no) => (timer = setTimeout(() => no(new Error("took longer than 60 s")), 60000)))]).finally(() => clearTimeout(timer));
    checks.push([name, true]); console.log(`PASS ${name} (${Math.round(performance.now() - t)} ms)`); }
  catch (e) { checks.push([name, false]); console.log(`FAIL ${name}: ${String(e.message ?? e).split("\n").slice(0, 4).join(" | ")}`); }
}
export const eq = (a, b, m = "") => { const [x, y] = [JSON.stringify(a), JSON.stringify(b)]; if (x !== y) throw new Error(`${m} expected ${y}, got ${x}`); };
export const ok = (v, m) => { if (!v) throw new Error(m); };
export function finish(app) {
  if (app?.errors.length) console.log("Console errors:", app.errors.slice(0, 8));
  const bad = checks.filter((c) => !c[1]).length;
  console.log(`${checks.length - bad} passed, ${bad} failed`);
  process.exitCode = bad || app?.errors.length ? 1 : 0;
}
