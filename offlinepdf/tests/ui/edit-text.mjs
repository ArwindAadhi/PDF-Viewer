// Text that is already in a PDF, changed by clicking and typing in the real app.
// The files come from: python tests/tools/text_fixtures.py ../.dev/tmp/text
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { check, eq, finish, launch, ok, root, sleep } from "./driver.mjs";
const a = await launch({ name: "et", port: 9369 }), { page } = a;
const from = path.resolve(root, "../.dev/tmp/text"), qpdf = path.join(root, "src-tauri/native/qpdf/qpdf.exe");
const file = (n) => { const to = path.join(a.dir, "files", n); fs.copyFileSync(path.join(from, n), to); return to; };
const st = async () => (await a.tab()).state;
const read = async (i = 0) => { const t = await a.tab(); return (await a.invoke("page_text", { doc: t.id, uid: t.state.pages[i].uid })).text.replace(/\s+/g, " "); };
const blocks = async (i = 0) => { const t = await a.tab(); return (await a.invoke("text_blocks", { doc: t.id, uid: t.state.pages[i].uid })).blocks; };
const tool = () => page.getByRole("button", { name: "Edit text", exact: false }).first().click();
/** Clicks into a piece of text at a share of its width and height. */
const into = async (words, fx = 0.5, fy = 0.5, i = 0, o = {}) => {
  const b = (await blocks(i)).find((b) => b.text.includes(words)); ok(b, `no block with ${words}`);
  const el = page.locator(`.page[data-index="${i}"] [data-block="${b.id}"]`); await el.waitFor({ state: "attached" });
  const r = await el.evaluate((e) => { const r = e.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; });
  await page.mouse.click(r[0] + r[2] * fx, r[1] + r[3] * fy, o);
  return b;
};
const typing = () => page.locator(".textinput").waitFor({ state: "attached" }).then(() => sleep(80));
const value = () => page.locator(".textinput").inputValue();
const quiet = () => sleep(250);
const note = () => page.locator(".textbar").innerText();
const canvas = (i = 0) => page.evaluate((i) => { const c = document.querySelector(`.page[data-index="${i}"] canvas`), o = document.createElement("canvas"); o.width = c.width; o.height = c.height; const g = o.getContext("2d"); g.drawImage(c, 0, 0); const d = g.getImageData(0, 0, c.width, c.height).data; let h = 0; for (let k = 0; k < d.length; k += 4) h = (h * 31 + d[k] + d[k + 1] * 3 + d[k + 2] * 7) | 0; return h; }, i);
const done = () => page.waitForFunction(() => { const s = window.offlinepdf.state(); return !s.blocking && !s.tabs.find((t) => t.id === s.active).state.dirty; }, null, { timeout: 15000 });
const plain = (f) => execFileSync(qpdf, ["--qdf", "--object-streams=disable", f, "-"], { maxBuffer: 1 << 28 }).toString("latin1");

await check("click into a heading, type, and see it on the page", async () => {
  await a.open(file("standard.pdf")); await a.painted(); await tool(); await page.locator(".tb").first().waitFor({ state: "attached" });
  eq(await page.locator(".tb").count(), 5, "outlines"); const before = await canvas();
  await into("Invoice number", 0.99); await typing(); await page.keyboard.type(" on Friday"); await quiet();
  eq(await value(), "Invoice number 1234 is due on Friday"); ok((await read()).includes("Invoice number 1234 is due on Friday"), await read());
  ok((await canvas()) !== before, "picture changed"); ok((await st()).dirty, "unsaved mark while typing"); await a.shot("text-typing");
  await page.keyboard.press("Escape"); await quiet(); ok(!(await page.locator(".textinput").count()), "typing ended"); ok((await st()).canUndo, "undo");
});
await check("the whole typing is one step to undo and to redo", async () => {
  await page.keyboard.press("Control+z"); await quiet(); ok(!(await read()).includes("Friday"), "undone"); ok(!(await st()).dirty, "clean again");
  await page.keyboard.press("Control+y"); await quiet(); ok((await read()).includes("due on Friday"), "redone");
});
await check("arrows, Home, End, selection and deleting", async () => {
  await into("Warm greetings", 0.5); await typing(); await page.keyboard.press("Home"); await page.keyboard.press("Control+Shift+ArrowRight"); await sleep(60);
  ok(await page.locator(".textlayer .sel").count() === 1, "selection shown"); await page.keyboard.type("Kind "); await quiet(); eq(await value(), "Kind greetings from Pondicherry");
  await page.keyboard.press("End"); for (let i = 0; i < 4; i++) await page.keyboard.press("Backspace"); await quiet(); eq(await value(), "Kind greetings from Pondich");
  await page.keyboard.press("Control+z"); await quiet(); ok((await value()).length > "Kind greetings from Pondich".length, "Ctrl+Z while typing"); await page.keyboard.press("Escape"); await quiet();
});
await check("a paragraph wraps, and up and down move between its lines", async () => {
  const b = await into("quick brown", 0.35, 0.12); await typing(); await page.keyboard.press("Home"); await page.keyboard.press("ArrowDown"); await sleep(60);
  const at = () => page.locator(".textinput").evaluate((t) => t.selectionStart); ok((await at()) > 40, `second line ${await at()}`);
  await page.keyboard.press("ArrowUp"); await sleep(60); eq(await at(), 0); await page.keyboard.type("Every single morning "); await quiet(); await a.shot("text-paragraph");
  await page.keyboard.press("Escape"); await quiet(); const n = (await blocks()).find((x) => x.id === b.id);
  ok(n.text.startsWith("Every single morning The quick"), n.text); ok(Math.abs(n.quad[1][0] - b.quad[1][0]) < 12, "same width"); ok((await read()).includes("Text below the line stays."), "rest stays");
});
await check("double click takes a word, a click elsewhere ends typing", async () => {
  await into("Total:", 0.9); await typing(); const r = await page.locator(".tb.now").evaluate((e) => { const r = e.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; });
  await page.mouse.dblclick(r[0] + r[2] * 0.2, r[1] + r[3] / 2); await sleep(80); await page.keyboard.type("Sum"); await quiet(); eq(await value(), "Sum: 99.50");
  await into("Text below", 0.5); await typing(); eq(await value(), "Text below the line stays."); await page.keyboard.press("Escape"); await quiet(); ok((await read()).includes("Sum: 99.50"), "kept");
});
await check("saving a copy while typing keeps everything; the old words are gone from the file", async () => {
  const copy = path.join(a.dir, "files", "standard copy.pdf"); await into("Sum:", 0.99); await typing(); await page.keyboard.type(" EUR");
  await a.answer(copy); await page.keyboard.press("Control+s"); await page.getByRole("button", { name: "Save a copy" }).click(); await done(); await quiet();
  const t = await read(); for (const w of ["due on Friday", "Kind greetings", "Every single morning", "Sum: 99.50 EUR"]) ok(t.includes(w), `${w} in ${t}`);
  execFileSync(qpdf, ["--check", copy]); const raw = plain(copy); ok(!raw.includes("Total") && !raw.includes("546F74616C"), "old words still in the file");
});
await check("words can be changed again after saving", async () => {
  await into("Sum:", 0.99); await typing(); await page.keyboard.type(" Žižka"); await quiet(); await page.keyboard.press("Escape"); await quiet(); ok((await read()).includes("99.50 EUR Žižka"), await read());
  await page.keyboard.press("Control+s"); const b = page.getByRole("button", { name: /Replace/ }); if (await b.isVisible({ timeout: 600 }).catch(() => false)) await b.click(); await done(); ok((await read()).includes("99.50 EUR Žižka"), "after saving");
});
await check("a letter missing in the PDF's own font: same font from Windows, or a note naming the closest one", async () => {
  await a.open(file("truetype.pdf")); await a.painted(); await sleep(400); await into("Budget", 0.99); await typing(); await page.keyboard.type(" JXkqz"); await sleep(600);
  ok((await read()).includes("Budget for March JXkqz"), await read()); ok(!(await note()).includes("closest"), await note()); await a.shot("text-font"); await page.keyboard.press("Escape"); await quiet();
  await a.open(file("cff.pdf")); await a.painted(); await sleep(400); await into("Meeting", 0.99); await typing(); await page.keyboard.type(" JQ"); await sleep(700); ok((await note()).includes("closest font on this computer"), await note()); await a.shot("text-closest"); await page.keyboard.press("Escape"); await quiet();
});
await check("letters no font can write are refused and nothing is lost", async () => {
  await into("Meeting", 0.99); await typing(); const was = await value(); await page.locator(".textinput").evaluate((t) => { t.setRangeText("\u{10FFFD}", t.value.length, t.value.length, "end"); t.dispatchEvent(new InputEvent("input", { bubbles: true })); }); await sleep(700);
  eq(await value(), was); ok((await page.locator(".textbar .warn").count()) === 1, await note()); await page.keyboard.press("Escape"); await quiet();
});
await check("Tamil and Hindi words can be typed", async () => {
  await a.open(file("browser.pdf")); await a.painted(); await sleep(400); await into("அழகு", 0.99); await typing(); await page.keyboard.type(" இனிமை हिन्दी"); await sleep(700);
  ok((await read()).includes("இனிமை"), await read()); await a.shot("text-tamil"); await page.keyboard.press("Escape"); await quiet();
});
await check("text in a form shared by pages changes on this page only", async () => {
  await a.open(file("shared.pdf")); await a.painted(); await sleep(400); const other = await read(1); await into("Shared stamp", 0.99); await typing(); await page.keyboard.type(" once"); await quiet(); await page.keyboard.press("Escape"); await quiet();
  ok((await read()).includes("Shared stamp text once"), await read()); eq(await read(1), other);
});
await check("text that runs into something else is pointed out", async () => {
  await a.open(file("table.pdf")); await a.painted(); await sleep(400); await into("Fresh", 0.9); await typing(); await page.keyboard.type(" from the northern hills of the country"); await quiet(); ok((await note()).includes("touches something"), await note()); ok(await page.locator(".tb.crowded").count() === 1, "red outline"); await a.shot("text-crowded");
  await page.keyboard.press("Escape"); await quiet();
});
await check("turned text and turned pages", async () => {
  await a.open(file("rotated.pdf")); await a.painted(); await sleep(400); for (const w of ["Upward", "Slanted"]) { const b = (await blocks()).find((b) => b.text.includes(w)); const el = page.locator(`[data-block="${b.id}"]`);
    // Slanted outlines do not fill their bounding box, so the click goes to the middle.
    const r = await el.evaluate((e) => { const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; }); await page.mouse.click(...r); await typing(); await page.keyboard.press("End"); await page.keyboard.type(" too"); await quiet(); await page.keyboard.press("Escape"); await quiet(); }
  const t = await read(); ok(t.includes("Upward words here too") && t.includes("Slanted words here too"), t); await a.shot("text-turned");
});
await check("a scan says that it has no text", async () => {
  await a.open(file("scan.pdf")); await a.painted(); await sleep(500); ok((await note()).includes("picture"), await note()); eq(await page.locator(".tb").count(), 0);
  await page.keyboard.press("v"); await sleep(150); eq(await page.locator(".textbar").count(), 0); await page.keyboard.press("x"); await sleep(500); ok((await note()).includes("picture"), "shortcut");
});
await check("a file whose owner forbids changes stays as it is", async () => {
  void a.open(file("locked.pdf")); await page.locator(".modal input").fill("open"); await page.keyboard.press("Enter"); await page.waitForFunction(() => { const s = window.offlinepdf.state(); return s.tabs.find((t) => t.id === s.active)?.name === "locked.pdf"; }); await a.painted(); await sleep(600); ok((await note()).includes("does not allow"), await note()); eq(await page.locator(".tb").count(), 0);
});
await check("unsaved words return after a crash", async () => {
  await page.keyboard.press("Control+w"); await sleep(300); await a.open(file("office.pdf")); await a.painted(); await sleep(400); await into("Quarterly", 0.99); await typing(); await page.keyboard.type(" 2027"); await sleep(1900); // the copy is written shortly after the last change
  a.proc.kill(); await sleep(800); const b = await launch({ name: "et", port: 9370, keepData: true }); const f = path.join(b.dir, "files", "office.pdf"); await b.page.waitForTimeout(500);
  // Other documents of this test have unsaved edits too, and each of them asks.
  void f; const restore = b.page.getByRole("button", { name: "Restore edits" }); try { for (let i = 0; i < 12 && (i < 1 || (await restore.count())); i++) { await restore.last().click({ timeout: 8000 }); await sleep(250); } await sleep(700);
  const t = await b.tab(); const all = await Promise.all((await b.page.evaluate(() => window.offlinepdf.state().tabs.map((t) => [t.id, t.name, t.state.pages[0].uid, t.state.dirty]))).filter((x) => x[1] === "office.pdf").map(async (x) => [(await b.invoke("page_text", { doc: x[0], uid: x[2] })).text, x[3]])); ok(t && all.some((x) => x[0].includes("Chennai 2027") && x[1]), JSON.stringify(all).slice(0, 200)); } finally { await b.close(); }
});
finish({ errors: a.errors.filter((e) => !/closed|disconnected/i.test(e)) });
await a.close().catch(() => {});
