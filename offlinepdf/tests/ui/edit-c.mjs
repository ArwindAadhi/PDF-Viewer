// Page decorations, crop, contents, properties, signature pictures and form clearing, each saved and reopened.
import { check, eq, finish, launch, ok, sleep } from "./driver.mjs";
import { formPdf, writePdf } from "./pdfs.mjs";
import path from "node:path";
const a = await launch({ name: "ec", port: 9353 }), { page } = a;
const p = (n) => path.join(a.dir, "files", n), settle = () => sleep(300), tab = () => a.tab(), st = async () => (await tab()).state;
const tools = async (item) => { await page.getByRole("button", { name: "Page tools" }).click(); await page.getByRole("menuitem", { name: item }).click(); };
const more = async (item) => { await page.getByRole("button", { name: "More", exact: true }).click(); await page.getByRole("menuitem", { name: item }).click(); };
let first = true;
const save = async () => { await page.locator(".viewport").focus(); await page.keyboard.press("Control+s"); if (first) await page.getByRole("button", { name: "Replace the original" }).click(); first = false; await page.waitForFunction(() => { const s = window.offlinepdf.state(); return !s.blocking && !s.tabs.find((t) => t.id === s.active).state.dirty; }, null, { timeout: 15000 }); await settle(); };
const text = async (i) => { const t = await tab(); return (await a.invoke("page_text", { doc: t.id, uid: t.state.pages[i].uid })).text; };
const pixel = (x, y) => page.evaluate(([x, y]) => { const c = document.querySelector('.page[data-index="0"] canvas'), o = document.createElement("canvas"); o.width = c.width; o.height = c.height; const g = o.getContext("2d"); g.drawImage(c, 0, 0); return [...g.getImageData(x * c.width, y * c.height, 1, 1).data].slice(0, 3); }, [x, y]);

await check("header, page numbers, watermark and background are saved into the pages", async () => {
  await a.open(a.file("11_text_100p.pdf")); await a.painted(); await tools("Header, footer, watermark"); await page.locator("fieldset").first().getByLabel("Left").fill("Quarterly பதிப்பு"); await page.getByRole("button", { name: "Add page numbers" }).click(); await page.getByPlaceholder("Draft").fill("SAMPLE"); await page.getByLabel("Page background").check(); await a.shot("decor"); await page.getByRole("button", { name: "Apply" }).click(); await settle(); await a.shot("decor-live");
  await save(); await a.painted(); const t = await text(6); ok(t.includes("7 / 100"), "page number"); ok(t.includes("SAMPLE"), "watermark"); ok(t.includes("Quarterly"), "header"); eq((await st()).decor, null); await sleep(500); const c = await pixel(0.02, 0.5); ok(c[2] < 240 && c[0] > 245, `background is ${c}`); await a.shot("decor-saved");
});
await check("crop margins, save, and the page keeps its smaller size", async () => {
  const w = (await st()).pages[0].w; await tools(/^Crop/); await page.getByLabel("Left (points)").fill("50"); await page.getByLabel("Top (points)").fill("30"); await page.getByRole("button", { name: "Crop", exact: true }).click(); await settle(); eq(Math.round((await st()).pages[0].w), Math.round(w - 50)); await save(); eq(Math.round((await st()).pages[0].w), Math.round(w - 50)); eq(Math.round((await st()).pages[1].w), Math.round(w));
});
await check("contents can be edited and survive saving", async () => {
  await page.getByRole("tab", { name: "Contents" }).click(); await page.getByRole("button", { name: "Edit contents" }).click(); const n = await page.locator('.rows input[aria-label="Title"]').count(); await page.getByRole("button", { name: /Add entry/ }).click(); await page.locator('.rows input[aria-label="Title"]').last().fill("Anhang"); await page.locator('.rows input[aria-label="Page"]').last().fill("42"); await page.getByRole("button", { name: "Apply" }).click(); await settle(); await save();
  const o = await a.invoke("outline", { doc: (await tab()).id }); const flat = (v) => v.flatMap((x) => [x, ...flat(x.children)]); const all = flat(o), last = all[all.length - 1]; eq(all.length, n + 1); eq([last.title, (await st()).pages.findIndex((q) => q.uid === last.page)], ["Anhang", 41]); await page.getByRole("treeitem").filter({ hasText: "Anhang" }).last().waitFor(); await page.getByRole("tab", { name: "Pages" }).click();
});
await check("document properties can be changed", async () => {
  await more("Document properties"); await page.getByLabel("Title", { exact: true }).fill("Überblick 2026"); await page.getByRole("button", { name: "Apply" }).click(); await settle(); await save(); eq((await a.invoke("document_info", { doc: (await tab()).id })).meta.Title, "Überblick 2026");
});
await check("draw a signature, place it, save it; undo removes it", async () => {
  await page.getByRole("button", { name: "Annotate" }).click(); await page.getByRole("button", { name: "Signature and pictures" }).click(); await page.getByRole("menuitem", { name: "Draw a signature" }).click(); const b = await page.locator(".pad").boundingBox(); await page.mouse.move(b.x + 80, b.y + 100); await page.mouse.down(); for (let i = 1; i < 12; i++) await page.mouse.move(b.x + 80 + i * 25, b.y + 100 + (i % 2 ? 40 : -30), { steps: 3 }); await page.mouse.up(); await page.getByRole("button", { name: "Use signature" }).click(); await page.waitForFunction(() => window.offlinepdf.state().tool === "image"); await settle();
  const q = await page.locator('.page[data-index="0"]').boundingBox(); await page.mouse.click(q.x + q.width * 0.3, q.y + 200); await settle(); eq((await st()).annots.map((x) => x.kind), ["image"]); await page.locator(".viewport").focus(); await page.keyboard.press("Control+z"); await settle(); eq((await st()).annots.length, 0); await page.keyboard.press("Control+y"); await settle(); await a.shot("signature-placed"); await save();
  const t = await tab(), m = await a.invoke("page_meta", { doc: t.id, uid: t.state.pages[0].uid }); eq(m.annots.filter((x) => x.subtype === 13).length, 1, "stamp annotation"); await a.shot("signature-saved");
});
await check("clear a form, undo, clear again and save", async () => {
  first = true; await a.open(formPdf(p("form.pdf"))); await a.painted(); await page.waitForFunction(() => { const s = window.offlinepdf.state(); return s.tabs.find((t) => t.id === s.active).form === 1; }); await page.keyboard.press("v"); await more("Clear form fields"); await settle(); eq((await st()).form, { agree: "", name: "", size: "" }); await page.locator(".viewport").focus(); await page.keyboard.press("Control+z"); await settle(); eq((await st()).form, {}); await more("Clear form fields"); await settle(); await save();
  const t = await tab(), f = Object.fromEntries((await a.invoke("page_meta", { doc: t.id, uid: t.state.pages[0].uid })).annots.map((x) => [x.field.name, x.field])); eq([f.name.value, f.agree.checked, f.size.value], ["", false, ""]);
});
await check("a damaged XFA form says so", async () => {
  const xdp = '<xdp:xdp xmlns:xdp="http://ns.adobe.com/xdp/"><template xmlns="http://www.xfa.org/schema/xfa-template/3.0/"/></xdp:xdp>';
  await a.open(writePdf(p("xfa.pdf"), ["<< /Type /Catalog /Pages 2 0 R /NeedsRendering true /AcroForm << /Fields [] /XFA 4 0 R >> >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] >>", `<< /Length ${xdp.length} >>\nstream\n${xdp}\nendstream`])); await page.getByRole("button", { name: "Fill in the form…" }).click(); await page.getByRole("alert").filter({ hasText: /damaged|does not keep its data/ }).waitFor(); await page.getByRole("button", { name: "Close the form" }).click(); await page.locator(".xfa").waitFor({ state: "detached" });
});
finish(a); await a.close();
