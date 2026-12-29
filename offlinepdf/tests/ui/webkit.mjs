// The interface in WebKit, the browser engine of the Mac version, with a Mac's name and Mac addresses. The Rust side is
// the running Windows app: every call is passed on to it, so only what WebKit does differently is under test.
// Needs once: PLAYWRIGHT_BROWSERS_PATH=.dev/pw npx playwright-core install webkit
import { webkit } from "playwright-core";
import http from "node:http"; import fs from "node:fs"; import path from "node:path";
import { launch, sleep, root } from "./driver.mjs";
const app = await launch({ name: "webkit", port: 9372 });
const file = path.join(path.dirname(app.file("11_text_100p.pdf", "mac.pdf")), "mac.pdf");
const types = { ".js": "text/javascript", ".css": "text/css", ".html": "text/html" };
const srv = http.createServer((q, r) => { const f = path.join(root, "dist", q.url === "/" ? "index.html" : q.url.split("?")[0]); fs.existsSync(f) ? r.writeHead(200, { "content-type": types[path.extname(f)] ?? "text/plain" }).end(fs.readFileSync(f)) : r.writeHead(404).end(); }).listen(9373);
const b = await webkit.launch(); const page = await b.newPage({ viewport: { width: 1280, height: 860 }, userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)" });
const errors = []; page.on("pageerror", (e) => errors.push(e.message)); page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
let first = true;
await page.exposeFunction("toApp", async (cmd, args) => {
  if (cmd.startsWith("plugin:")) return { ok: null };
  const r = await app.page.evaluate(async ([c, a]) => { try { return { ok: await window.__TAURI_INTERNALS__.invoke(c, a) }; } catch (e) { return { bad: e }; } }, [cmd, args]);
  if (cmd === "startup" && first) { first = false; r.ok.files = [file]; r.ok.settings.tabs = undefined; }
  return r;
});
await page.exposeFunction("picture", (u) => app.page.evaluate(async (u) => { const r = await fetch(u.replace("doc://localhost", "http://doc.localhost")); const d = new Uint8Array(await r.arrayBuffer()); let s = ""; for (let i = 0; i < d.length; i += 32768) s += String.fromCharCode(...d.subarray(i, i + 32768)); return { status: r.status, head: [...r.headers], data: btoa(s) }; }, u));
await page.addInitScript(() => {
  let n = 0; const real = window.fetch.bind(window); window.asked = [];
  window.__TAURI_INTERNALS__ = { metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } }, transformCallback: () => ++n, unregisterCallback() {}, invoke: async (c, a) => { const r = await window.toApp(c, JSON.parse(JSON.stringify(a ?? {}))); if ("bad" in r) throw r.bad; return r.ok; } };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.fetch = async (u, o) => { if (!String(u).startsWith("doc://")) return real(u, o); window.asked.push(String(u)); const p = await window.picture(String(u)); return new Response(Uint8Array.from(atob(p.data), (c) => c.charCodeAt(0)), { status: p.status, headers: p.head }); };
});
let bad = 0; const ok = (name, v, more = "") => { console.log(v ? "PASS" : "FAIL", name, more); if (!v) bad++; };
await page.goto("http://localhost:9373/");
await page.waitForFunction(() => window.offlinepdf?.timings.at(-1)?.sharp, null, { timeout: 15000 }).catch(() => 0);
ok("opens the file it was started with and draws it", await page.evaluate(() => !!window.offlinepdf?.timings.at(-1)?.sharp), await page.evaluate(() => `ImageDecoder: ${"ImageDecoder" in window}, pictures asked: ${window.asked.length}`));
await sleep(500); fs.mkdirSync(path.join(root, "../.dev/tmp/ui"), { recursive: true }); await page.screenshot({ path: path.join(root, "../.dev/tmp/ui/webkit.png") });
ok("pages are not blank", await page.evaluate(() => [...document.querySelectorAll("canvas")].some((c) => { if (!c.width) return false; const x = Object.assign(document.createElement("canvas"), { width: c.width, height: c.height }).getContext("2d"); x.drawImage(c, 0, 0); const d = x.getImageData(0, 0, c.width, c.height).data; let k = 0; for (let i = 0; i < d.length; i += 4) if (d[i + 3] && d[i] < 100) k++; return k > 200; })));
await page.keyboard.press("Meta+f"); await page.waitForFunction(() => document.activeElement?.tagName === "INPUT", null, { timeout: 5000 }).catch(() => 0); await page.keyboard.type("engine"); await sleep(1500);
ok("Command F searches", await page.evaluate(() => document.activeElement?.tagName === "INPUT" && document.activeElement.value === "engine"));
ok("no errors", !errors.length, errors.slice(0, 5).join(" | "));
await b.close(); srv.close(); await app.close(); process.exit(bad ? 1 : 0);
