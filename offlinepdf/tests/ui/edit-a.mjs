// Annotations drawn in the real app, saved, reopened and changed again.
import { check, eq, finish, launch, ok, sleep } from "./driver.mjs";
import fs from "node:fs";
import path from "node:path";
const a = await launch({ name: "ea", port: 9351 }), { page } = a;
const f = a.file("11_text_100p.pdf"), before = fs.readFileSync(f), copy = path.join(a.dir, "files", "copy.pdf");
const st = async () => (await a.tab()).state, settle = () => sleep(300);
const saved = async (n) => { await page.waitForFunction(() => { const s = window.offlinepdf.state(); return !s.blocking && !s.tabs.find((t) => t.id === s.active).state.dirty; }, null, { timeout: 15000 }); if (n) ok((await a.tab()).name === n, `tab is ${(await a.tab()).name}`); };
const metaOf = async (i = 0) => { const t = await a.tab(); return a.invoke("page_meta", { doc: t.id, uid: t.state.pages[i].uid }); };
const at = async (x, y) => { const b = await page.locator('.page[data-index="0"]').boundingBox(); return [b.x + x * b.width, b.y + y * b.height]; };
const drag = async (p, q) => { await page.mouse.move(...(await at(...p))); await page.mouse.down(); await page.mouse.move(...(await at(...q)), { steps: 8 }); await page.mouse.up(); await settle(); };
const tool = (n) => page.locator(".annotbar").getByRole("button", { name: n, exact: true }).click();
/** Color of one spot of the page as it is on screen, from the page's own canvas. */
const pixel = (x, y) => page.evaluate(([x, y]) => { const c = document.querySelector('.page[data-index="0"] canvas'), o = document.createElement("canvas"); o.width = c.width; o.height = c.height; const g = o.getContext("2d"); g.drawImage(c, 0, 0); return [...g.getImageData(x * c.width, y * c.height, 1, 1).data].slice(0, 3); }, [x, y]);

await check("draw every kind of annotation", async () => {
  await a.open(f); await a.painted(); await page.getByRole("button", { name: "Annotate" }).click(); await page.keyboard.press("Control+1"); await settle();
  await tool("Rectangle"); await drag([0.55, 0.62], [0.8, 0.7]);
  await tool("Ellipse"); await drag([0.55, 0.72], [0.8, 0.8]);
  await tool("Line"); await drag([0.1, 0.65], [0.4, 0.7]);
  await tool("Arrow"); await drag([0.1, 0.72], [0.4, 0.78]);
  await tool("Pen (P)"); await drag([0.1, 0.82], [0.4, 0.86]);
  await tool("Highlighter pen"); await drag([0.55, 0.84], [0.8, 0.85]);
  await tool("Text (T)"); await page.mouse.click(...(await at(0.1, 0.9))); await page.locator(".text-edit").fill("Grüße தமிழ் 你好"); await page.keyboard.press("Escape"); await settle();
  await tool("Sticky note (N)"); await page.mouse.click(...(await at(0.9, 0.3))); await page.locator(".note-edit").fill("Remember this"); await page.keyboard.press("Escape"); await settle();
  await tool("Highlight text"); await drag([0.15, 0.2], [0.6, 0.2]);
  eq((await st()).annots.map((x) => x.kind), ["rect", "ellipse", "line", "arrow", "ink", "marker", "text", "note", "highlight"]); await a.shot("annots-drawn");
});
await check("the first save asks; saving a copy leaves the original untouched (old bug 6)", async () => {
  await a.answer(copy); await page.keyboard.press("Control+s"); await page.locator(".modal.saveway").waitFor(); await a.shot("saveway"); await page.getByRole("button", { name: "Save a copy" }).click(); await saved("copy.pdf");
  ok(before.equals(fs.readFileSync(f)), "original changed"); ok(fs.existsSync(copy), "copy missing"); await settle(); await a.painted(); await a.shot("annots-saved");
  const m = await metaOf(); eq(m.annots.length, 9 + (m.annots.some((x) => x.subtype === 16) ? 1 : 0), "annotations in the file"); eq((await st()).annots.length, 0);
  ok(m.annots.some((x) => x.contents === "Remember this"), "note text"); ok(m.annots.some((x) => x.contents === "Grüße தமிழ் 你好"), "text box");
});
await check("saved annotations are drawn by the page itself and can be edited again", async () => {
  await sleep(500); let c = [255, 255, 255]; for (let x = 0.546; x < 0.556; x += 0.001) { const q = await pixel(x, 0.66); if (q[1] < c[1]) c = q; } ok(c[0] > 150 && c[1] < 140 && c[2] < 140, `rectangle edge is ${c}`);
  await page.locator('[data-annot]').first().waitFor({ state: "attached" }); const [x, y] = await at(0.67, 0.66);
  await page.keyboard.press("v"); await page.mouse.move(x, y); await page.mouse.down(); await page.mouse.move(x, y - 60, { steps: 6 }); await page.mouse.up(); await settle();
  eq((await st()).annots.map((q) => q.kind), ["rect"]); await page.keyboard.press("Control+s"); await saved("copy.pdf");
  eq((await metaOf()).annots.filter((q) => q.subtype === 5).length, 1, "one rectangle, not two");
});
await check("delete a saved annotation, undo it, then delete and save", async () => {
  const n = (await metaOf()).annots.length; await settle(); const [x, y] = await at(0.67, 0.76); await page.mouse.click(x, y); await settle(); await page.keyboard.press("Delete"); await settle(); eq((await st()).removed.length, 1);
  await page.keyboard.press("Control+z"); await settle(); eq((await st()).removed.length, 0); await page.mouse.click(x, y); await settle(); await page.keyboard.press("Delete"); await settle(); await page.keyboard.press("Control+s"); await saved(); eq((await metaOf()).annots.length, n - 1);
});
await check("eraser removes a pen stroke", async () => { const n = (await metaOf()).annots.length; await tool("Eraser (E)"); await drag([0.25, 0.8], [0.25, 0.88]); ok((await st()).removed.length >= 1, "nothing erased"); await page.keyboard.press("v"); await page.keyboard.press("Control+s"); await saved(); ok((await metaOf()).annots.length < n, "stroke still there"); });
await check("page order and contents survive two saves in a row (old bugs 1 and 5)", async () => {
  await page.locator(".viewport").focus(); const u = (await st()).pages.map((p) => p.uid), id = (await a.tab()).id;
  const text = async (i) => (await a.invoke("page_text", { doc: id, uid: (await st()).pages[i].uid })).text.slice(0, 200);
  const [t0, t1, t2] = [await text(0), await text(1), await text(2)];
  await a.invoke("edit", { doc: id, op: { op: "move", pages: [u[2]], to: 0 } }).catch((e) => { throw new Error(JSON.stringify(e)); });
  await page.evaluate(() => window.dispatchEvent(new Event("focus"))); await page.keyboard.press("Control+r"); await settle(); await page.keyboard.press("Control+s"); await saved(); await page.keyboard.press("Control+r"); await settle(); await page.keyboard.press("Control+s"); await saved();
  eq([await text(0), await text(1), await text(2)], [t2, t0, t1]);
});
await check("nothing temporary stays in the folder", async () => eq(fs.readdirSync(path.dirname(f)).sort(), ["11_text_100p.pdf", "copy.pdf"]));
finish(a); await a.close();
