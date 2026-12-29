// The phone interface in the real app: phone-size screen, real touch events, and answers of the test in place of the
// Android side (picker, share, print), which only exists on a phone.
import { copyFileSync } from "node:fs";
import path from "node:path";
import { fixtures, launch, scratch, sleep } from "./driver.mjs";

const app = await launch({ name: "phone", port: 9371 });
const { page } = app;
const cdp = await page.context().newCDPSession(page);
let passed = 0, failed = 0;
const test = async (name, f) => {
  const t = performance.now();
  try { await f(); passed++; console.log(`PASS ${name} (${Math.round(performance.now() - t)} ms)`); }
  catch (e) { failed++; console.log(`FAIL ${name}: ${e.message.split("\n").slice(0, 3).join(" ")}`); await app.shot(`phone-fail-${failed}`).catch(() => {}); }
};
const ok = (v, m) => { if (!v) throw new Error(m); };
const until = async (f, m, ms = 8000) => { const t = Date.now(); while (!(await f())) { if (Date.now() - t > ms) throw new Error(m); await sleep(50); } };

const docs = path.join(app.dir, "files");
await cdp.send("Emulation.setDeviceMetricsOverride", { width: 390, height: 780, deviceScaleFactor: 2, mobile: true });
await cdp.send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
await cdp.send("Emulation.setUserAgentOverride", { userAgent: "Mozilla/5.0 (Linux; Android 15; Phone) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36" });
await page.addInitScript((docs) => {
  const real = window.fetch;
  window.__phone = { calls: [], pick: [], incoming: [] };
  const reply = (v) => new Response(JSON.stringify(v ?? null), { headers: { "Content-Type": "application/json", "Tauri-Response": "ok" } });
  window.fetch = async (u, o) => {
    const c = decodeURIComponent(String(u)).split("/").pop();
    if (!/^(phone_|print_copy|plugin:app\|)/.test(c)) return real(u, o);
    const a = o?.body ? JSON.parse(typeof o.body === "string" ? o.body : new TextDecoder().decode(o.body)) : {};
    window.__phone.calls.push([c, a]);
    if (c === "phone_pick") return reply({ paths: window.__phone.pick.splice(0), problem: "" });
    if (c === "phone_incoming") return reply({ paths: window.__phone.incoming.splice(0), problem: "" });
    if (c === "phone_folder") return reply(docs);
    if (c === "phone_free") return reply(`${docs}\\${a.name}`);
    if (c === "phone_export") return reply(true);
    if (c === "plugin:app|register_listener") window.__phone.back = +String(a.handler).split(":").pop();
    return reply(null);
  };
}, docs);
await page.reload();
await page.waitForFunction(() => window.offlinepdf?.state().ready && window.__phone.back !== undefined, null, { timeout: 15000 });

const calls = (c) => page.evaluate((c) => window.__phone.calls.filter((x) => x[0] === c).map((x) => x[1]), c);
let n = 0;
const back = async () => { await page.evaluate(([id, index]) => window.__TAURI_INTERNALS__.runCallback(id, { index, message: { canGoBack: false } }), [await page.evaluate(() => window.__phone.back), n++]); await sleep(120); };
const touch = (type, ...pts) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: pts.map(([x, y], id) => ({ x, y, id })) });
const tapAt = async (x, y) => { await touch("touchStart", [x, y]); await touch("touchEnd"); };
const tap = async (sel) => { await page.locator(sel).first().scrollIntoViewIfNeeded(); const b = await page.locator(sel).first().boundingBox(); ok(b, `${sel} is not visible`); await tapAt(b.x + b.width / 2, b.y + b.height / 2); await sleep(150); };
const zoom = () => page.evaluate(() => { const c = document.querySelector(".page"); return c.getBoundingClientRect().width; });

await test("the start screen fits the phone and offers only what works there", async () => {
  await app.shot("phone-home");
  ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll("button")].filter((b) => b.offsetParent && !b.closest(".tabs")).every((b) => b.getBoundingClientRect().right <= innerWidth + 1)), "something is wider than the screen");
  const text = await page.innerText("body");
  for (const w of ["Convert", "Explorer", "folder", "Ctrl"]) ok(!text.includes(w), `the word ${w} is shown`);
});
await test("a picked file opens, the page is drawn and fits the width", async () => {
  copyFileSync(path.join(fixtures, "12_text_500p.pdf"), path.join(docs, "text.pdf"));
  await page.evaluate((p) => window.__phone.pick.push(p), path.join(docs, "text.pdf"));
  await tap(".quick button");
  await app.painted(0);
  ok(JSON.stringify((await calls("phone_pick"))[0].types) === '["application/pdf"]', "the picker was not limited to PDF");
  const w = await zoom();
  ok(w > 300 && w <= 390, `page is ${w} wide`);
  await sleep(400);
  await app.shot("phone-reader");
  ok(await page.evaluate(() => { const t = document.querySelector(".toolbar"); return t.scrollWidth <= t.clientWidth + 4; }), "the toolbar does not fit");
});
await test("one finger scrolls and two fingers zoom around their middle", async () => {
  const top = () => page.evaluate(() => document.querySelector(".viewport").scrollTop);
  const t0 = await top();
  await touch("touchStart", [200, 600]);
  for (let y = 580; y >= 250; y -= 30) await touch("touchMove", [200, y]);
  await touch("touchEnd");
  await until(async () => (await top()) > t0 + 150, "the page did not scroll");
  await sleep(600);
  const w = await zoom();
  await touch("touchStart", [150, 400], [250, 400]);
  for (let d = 55; d <= 110; d += 5) { await touch("touchMove", [200 - d, 400], [200 + d, 400]); await sleep(16); }
  await touch("touchEnd");
  await sleep(300);
  const z = (await zoom()) / w;
  ok(z > 1.8 && z < 2.5, `zoom changed by ${z.toFixed(2)}, the fingers by 2.2`);
  ok(!(await app.tab()).sel, "zooming selected text");
});
await test("a long press selects a word and a tap puts it away", async () => {
  await page.evaluate(() => document.querySelector(".viewport").scrollTo(0, 0));
  await sleep(500);
  const at = await page.evaluate(async () => {
    const s = window.offlinepdf.state(), t = s.tabs.find((x) => x.id === s.active), p = t.state.pages[0];
    const m = await window.__TAURI_INTERNALS__.invoke("page_text", { doc: t.id, page: p.uid }).catch((e) => ({ e: JSON.stringify(e) }));
    const b = document.querySelector(".page").getBoundingClientRect();
    return { m: JSON.stringify(m).slice(0, 200), b: [b.x, b.y, b.width, b.height] };
  });
  let sel = null;
  // Looks for the first line of text from the top of the page.
  for (let y = Math.max(130, at.b[1] + 20); y < 700 && !sel; y += 22) {
    await touch("touchStart", [150, y]);
    await sleep(560);
    await touch("touchEnd");
    await sleep(120);
    sel = (await app.tab()).sel;
  }
  ok(sel, "nothing was selected");
  ok(sel.b[1] > sel.a[1] && sel.b[1] - sel.a[1] < 30, `selected ${JSON.stringify(sel)}`);
  await app.shot("phone-select");
  await tapAt(200, 640);
  await until(async () => !(await app.tab()).sel, "the selection stayed");
});
await test("a finger draws, two fingers do not", async () => {
  await tap('.toolbar button:has-text("Annotate"), .toolbar button[title="Annotate"]');
  await page.evaluate(() => document.querySelector('.annotbar button[title^="Pen"]').click());
  await sleep(200);
  await touch("touchStart", [120, 400]);
  for (let i = 0; i < 12; i++) await touch("touchMove", [120 + i * 12, 400 + (i % 4) * 8]);
  await touch("touchEnd");
  await until(async () => (await app.tab()).state.dirty, "nothing was drawn");
  const count = async () => { const s = (await app.tab()).state; return JSON.stringify(s.annots ?? s.pages.map((p) => p.annots)).length; };
  const c = await count();
  await touch("touchStart", [150, 400], [250, 400]);
  for (let d = 50; d >= 30; d -= 4) { await touch("touchMove", [200 - d, 400], [200 + d, 400]); await sleep(16); }
  await touch("touchEnd");
  await sleep(300);
  ok((await count()) === c, "zooming drew something");
  await app.shot("phone-draw");
});
await test("the back button closes things one after the other", async () => {
  await back(); // drawing tool and its bar
  ok(!(await app.state()).annotBar, "the bar is still open");
  await tap('.toolbar button[title^="Side panel"]');
  await sleep(500);
  await app.shot("phone-panel");
  ok(await page.locator(".panel").isVisible(), "no panel");
  await back();
  ok(!(await app.state()).ui.panel, "the panel is still open");
  await tap('.toolbar button[title="More"]');
  await app.shot("phone-menu");
  ok(await page.evaluate(() => { const i = [...document.querySelectorAll(".pop .item")].filter((x) => { const b = x.getBoundingClientRect(); return b.top >= 0 && b.bottom <= innerHeight; }); return i.length > 5 && i.slice(0, 5).every((x) => { const b = x.getBoundingClientRect(); return x.contains(document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2)); }); }), "the menu is covered by something");
  const items = await page.innerText(".pop");
  for (const w of ["Share…", "Save to phone…", "Print…", "Merge"]) ok(items.includes(w), `${w} is missing`);
  for (const w of ["OCR", "certificate", "Convert", "fast web", "Full screen"]) ok(!items.includes(w), `${w} cannot work here`);
  await back();
  ok(!(await page.locator(".pop").count()), "the menu is still open");
});
await test("Share saves first and hands over the file of the app", async () => {
  await tap('.toolbar button[title="More"]');
  await tap('.item:has-text("Share…")');
  await page.locator('.modal:has-text("stays as it was")').waitFor();
  await app.shot("phone-save");
  await page.locator('.modal button.primary').click();
  await until(async () => (await calls("phone_share")).length === 1, "nothing was shared");
  ok((await calls("phone_share"))[0].path.endsWith("text.pdf"), "another file was shared");
  ok(!(await app.tab()).state.dirty, "the edits were not saved");
});
await test("Save as asks for a name and Save to phone passes the new file on", async () => {
  await tap('.toolbar button[title="More"]');
  await tap('.item:has-text("Save as…")');
  await page.locator(".modal input").fill("My notes");
  await page.locator(".modal button.primary").click();
  await until(async () => (await app.tab()).name === "My notes.pdf", "it was not saved under the new name");
  await tap('.toolbar button[title="More"]');
  await tap('.item:has-text("Save to phone…")');
  await until(async () => (await calls("phone_export")).length === 1, "nothing was exported");
  ok((await calls("phone_export"))[0].path.endsWith("My notes.pdf"), "another file was exported");
});
await test("pages are chosen with a long press and moved by number", async () => {
  await tap('.toolbar button[title^="Side panel"]');
  await page.locator('[data-thumb="1"]').waitFor();
  await page.evaluate(() => document.querySelector('[data-thumb="1"]').dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })));
  await until(async () => (await app.tab()).picked.length === 1, "no page was chosen");
  const uid = (await app.tab()).picked[0];
  await tap('.pagetools button[title="Page tools"]');
  await tap('.item:has-text("Move this page")');
  await page.locator(".modal input").fill("0");
  await page.locator(".modal button.primary").click();
  await until(async () => (await app.tab()).state.pages[0].uid === uid, "the page did not move");
  await back();
});
await test("a file from another app opens when the app comes back", async () => {
  copyFileSync(path.join(fixtures, "12_text_500p.pdf"), path.join(docs, "from mail.pdf"));
  await page.evaluate((p) => { window.__phone.incoming.push(p); document.dispatchEvent(new Event("visibilitychange")); }, path.join(docs, "from mail.pdf"));
  await until(async () => (await app.tab())?.name === "from mail.pdf", "it did not open");
});
await test("back leads to the start and then puts the app into the background", async () => {
  for (let i = 0; i < 8 && (await app.state()).active !== null; i++) await back();
  ok((await app.state()).active === null, "a document is still shown");
  await back();
  await until(async () => (await calls("phone_home")).length === 1, "the app did not go to the background");
  for (const [i, name] of ["all", "favorites", "collections", "settings"].entries()) {
    await tap(`nav .nav:nth-of-type(${i + 3})`);
    await sleep(350);
    await app.shot(`phone-${name}`);
    ok(await page.evaluate(() => [...document.querySelectorAll("main *")].filter((b) => b.offsetParent).every((b) => b.getBoundingClientRect().right <= innerWidth + 1)), `${name} is wider than the screen`);
  }
});
ok(scratch, "");
const bad = app.errors.filter((e) => !/ResizeObserver/.test(e));
if (bad.length) { failed++; console.log("FAIL errors in the console:", bad.slice(0, 3).join(" | ")); }
console.log(`${passed} passed, ${failed} failed`);
await app.close();
process.exit(failed ? 1 : 0);
