// Forms, failed saves, signatures, passwords, extract, split and merge.
import { check, eq, finish, launch, ok, sleep } from "./driver.mjs";
import { formPdf, signedPdf } from "./pdfs.mjs";
import fs from "node:fs";
import path from "node:path";
const a = await launch({ name: "eb", port: 9352 }), { page } = a;
const dir = path.join(a.dir, "files"), p = (n) => path.join(dir, n), settle = () => sleep(300), st = async () => (await a.tab()).state;
const saved = () => page.waitForFunction(() => { const s = window.offlinepdf.state(); return !s.blocking && !s.tabs.find((t) => t.id === s.active).state.dirty; }, null, { timeout: 15000 });
const idle = () => page.waitForFunction(() => !window.offlinepdf.state().blocking);
const metaOf = async (i = 0) => { const t = await a.tab(); return a.invoke("page_meta", { doc: t.id, uid: t.state.pages[i].uid }); };
const pagesOf = async (f, password = null) => (await a.invoke("probe_pdf", { path: f, password })).pages;
const tools = async (item) => { await page.getByRole("button", { name: "Page tools" }).click(); await page.getByRole("menuitem", { name: item }).click(); };
const more = async (item) => { await page.getByRole("button", { name: "More", exact: true }).click(); await page.getByRole("menuitem", { name: item }).click(); };
const toastText = async (re) => { await page.locator(".toast").filter({ hasText: re }).first().waitFor(); };

await check("fill in a form, replace the original on request, and reopen it", async () => {
  await a.open(formPdf(p("form.pdf"))); await a.painted(); const name = page.getByLabel("name", { exact: true }); ok(/, 0\.1\)$/.test(await name.evaluate((e) => getComputedStyle(e).backgroundColor)), "an untouched field must not cover the page's own text"); await name.fill("Käthe Ω"); await page.getByRole("checkbox", { name: "agree" }).click(); await page.getByLabel("size", { exact: true }).selectOption("Large"); await settle();
  eq((await st()).form, { agree: "Ja", name: "Käthe Ω", size: "Large" }); await page.locator(".viewport").focus(); await page.keyboard.press("Control+s"); await page.getByRole("button", { name: "Replace the original" }).click(); await saved(); await sleep(600);
  const f = Object.fromEntries((await metaOf()).annots.map((x) => [x.field.name, x.field])); eq([f.name.value, f.agree.checked, f.size.value], ["Käthe Ω", true, "Large"]);
  eq(await page.getByRole("checkbox", { name: "agree" }).getAttribute("aria-checked"), "true"); await a.shot("form-saved");
  await page.getByRole("checkbox", { name: "agree" }).click(); await settle(); await page.locator(".viewport").focus(); await page.keyboard.press("Control+s"); await saved(); eq((await metaOf()).annots.find((x) => x.field.name === "agree").field.checked, false, "second save, no question");
});
await check("a failed save keeps the document open with its edits (old bug 3)", async () => {
  const f = a.file("01_ordinary.pdf", "locked.pdf"), before = fs.readFileSync(f); await a.open(f); await a.painted(); await page.locator(".viewport").focus(); await page.keyboard.press("Control+r"); await settle(); fs.chmodSync(f, 0o444);
  await page.keyboard.press("Control+s"); await page.getByRole("button", { name: "Replace the original" }).click(); await toastText(/Not saved.*read-only/); await a.shot("save-failed"); await idle(); ok((await st()).dirty, "edits are gone"); eq((await a.tab()).path.endsWith("locked.pdf"), true); ok(before.equals(fs.readFileSync(f)), "file changed");
  fs.chmodSync(f, 0o666); await page.keyboard.press("Control+s"); await saved(); ok(!before.equals(fs.readFileSync(f)), "saved after unlocking");
});
await check("a file changed by another program is not overwritten silently (old bug 6)", async () => {
  const f = p("locked.pdf"); fs.unlinkSync(f); fs.copyFileSync(p("form.pdf"), f); await page.locator(".viewport").focus(); await page.keyboard.press("Control+r"); await settle(); const other = fs.readFileSync(f);
  await page.keyboard.press("Control+s"); await page.getByText("Replace the newer file?").waitFor(); await page.keyboard.press("Escape"); await idle(); ok(other.equals(fs.readFileSync(f)), "overwritten"); ok((await st()).dirty, "edits kept");
  await a.answer(p("rescued.pdf")); await page.keyboard.press("Control+Shift+s"); await saved(); ok(other.equals(fs.readFileSync(f)), "overwritten by save as"); eq((await a.tab()).name, "rescued.pdf");
});
await check("saving a signed document warns first and never keeps a false signature", async () => {
  await a.open(signedPdf(p("signed.pdf"))); await a.painted(); await page.locator(".viewport").focus(); await page.keyboard.press("Control+r"); await settle(); await page.keyboard.press("Control+s"); await page.getByRole("button", { name: "Replace the original" }).click(); await page.getByText("Saving removes the digital signature").waitFor(); await page.getByRole("button", { name: "Cancel" }).click(); await idle(); ok((await st()).dirty, "still unsaved");
  await page.keyboard.press("Control+s"); await page.getByRole("button", { name: "Save without the signature" }).click(); await saved(); const s = fs.readFileSync(p("signed.pdf"), "latin1"); ok(!s.includes("PPKLite") && !s.includes("/Sig"), "signature left behind"); await a.shot("signature-dropped");
});
await check("a protected file keeps its password (old bug 4)", async () => {
  const f = a.file("07_password_protected.pdf", "secret.pdf"); void a.open(f); await page.locator(".modal input").fill("offline123"); await page.keyboard.press("Enter"); await page.waitForFunction(() => { const s = window.offlinepdf.state(); return s.tabs.find((t) => t.id === s.active)?.name === "secret.pdf"; }); await a.painted(); await page.locator(".viewport").focus(); await page.keyboard.press("Control+r"); await settle();
  await page.keyboard.press("Control+s"); await page.getByRole("button", { name: "Replace the original" }).click(); await saved();
  eq(await page.evaluate((f) => window.__TAURI_INTERNALS__.invoke("probe_pdf", { path: f, password: null }).then(() => "opened", (e) => e.code), f), "password"); ok((await pagesOf(f, "offline123")) > 0, "opens with it");
});
await check("extract the selected pages, with unsaved edits", async () => {
  const f = a.file("11_text_100p.pdf"); await a.open(f); await a.painted(); await tools("Select by number"); await page.locator(".modal input").fill("2-4, 9"); await page.keyboard.press("Enter"); await settle(); await a.answer(p("part.pdf")); await tools(/^Extract 4 pages/); await toastText(/Extracted 4 pages/); eq(await pagesOf(p("part.pdf")), 4); ok(!(await st()).dirty, "source untouched");
});
await check("split every 30 pages without replacing files", async () => {
  fs.mkdirSync(p("out")); for (const round of [4, 8]) { await tools("Split document"); await page.getByLabel("Pages per file").fill("30"); if (round === 4) await a.shot("split"); await a.answer(p("out")); await page.getByRole("button", { name: "Choose folder and split" }).click(); await page.locator(".modal").waitFor({ state: "detached", timeout: 20000 }); eq(fs.readdirSync(p("out")).length, round); }
  const n = []; for (const x of fs.readdirSync(p("out"))) n.push(await pagesOf(path.join(p("out"), x))); eq(n.sort((x, y) => x - y), [10, 10, 30, 30, 30, 30, 30, 30]);
});
await check("split by ranges and by contents", async () => {
  await tools("Split document"); await page.getByText("One file per range").click(); await page.getByLabel("Page ranges").fill("1-3, 200"); ok(await page.getByRole("button", { name: "Choose folder and split" }).isDisabled(), "bad range accepted"); await page.getByLabel("Page ranges").fill("1-3, 50");
  fs.mkdirSync(p("out2")); await a.answer(p("out2")); await page.getByRole("button", { name: "Choose folder and split" }).click(); await page.locator(".modal").waitFor({ state: "detached" }); eq(fs.readdirSync(p("out2")).sort(), ["11_text_100p - page 50.pdf", "11_text_100p - pages 1-3.pdf"]);
});
await check("merge files, a page range and a protected file into one", async () => {
  await more("Merge with other PDFs"); await page.locator(".mergelist li").waitFor(); await a.answer([p("part.pdf"), p("secret.pdf")]); await page.getByRole("button", { name: "Add files" }).click(); await page.locator(".modal.password input").fill("offline123"); await page.keyboard.press("Enter"); await page.waitForFunction(() => document.querySelectorAll(".mergelist li").length === 3);
  await page.getByLabel("Pages of 11_text_100p.pdf").fill("5-6"); await page.getByRole("button", { name: "Move part.pdf up" }).click(); await a.shot("merge"); const secret = await pagesOf(p("secret.pdf"), "offline123"); await a.answer(p("merged.pdf")); await page.getByRole("button", { name: "Merge", exact: true }).click(); await page.waitForFunction(() => { const s = window.offlinepdf.state(); return s.tabs.find((t) => t.id === s.active)?.name === "merged.pdf"; });
  eq((await st()).pages.length, 4 + 2 + secret); const o = await a.invoke("outline", { doc: (await a.tab()).id }); eq(o.map((x) => x.title), ["part", "11_text_100p", "secret"]);
});
await check("print a range with edits to a PDF printer", async () => {
  await a.open(p("form.pdf")); await a.painted(); await page.locator(".viewport").focus(); await page.keyboard.press("Control+p"); await page.locator(".modal.print select").first().waitFor(); await a.shot("print"); await page.keyboard.press("Escape");
  const list = await a.invoke("printers"); if (!list.some((x) => x.name === "Microsoft Print to PDF")) return console.log("BLOCKED no PDF printer on this PC");
  await a.open(p("11_text_100p.pdf")); const t = await a.tab(), out = p("printed.pdf");
  const n = await page.evaluate(([doc, output]) => { const id = window.__TAURI_INTERNALS__.transformCallback(() => {}); return window.__TAURI_INTERNALS__.invoke("print_document", { doc, id: "t1", on: `__CHANNEL__:${id}`, job: { printer: "Microsoft Print to PDF", pages: [0, 4], copies: 2, collate: true, sides: "one", gray: false, fit: true, date: "x", output } }); }, [t.id, out]);
  // Windows goes on writing the file after the job was handed over. Printed letters are outlines, so look at the ink.
  const whole = () => fs.existsSync(out) && fs.readFileSync(out).subarray(-1024).includes("%%EOF"); for (let i = 0, last = -1; i < 80; i++) { const size = fs.existsSync(out) ? fs.statSync(out).size : 0; if (whole() && size === last) break; last = size; await sleep(400); }
  eq(n, 4); eq(await pagesOf(out), 4); await a.open(out); await a.painted(); await sleep(800); await a.shot("printed");
  const ink = await page.evaluate(() => { const c = document.querySelector('.page[data-index="0"] canvas'), o = document.createElement("canvas"); o.width = c.width; o.height = c.height; const g = o.getContext("2d"); g.drawImage(c, 0, 0); const d = g.getImageData(0, 0, c.width, c.height).data; let k = 0; for (let i = 0; i < d.length; i += 4) if (d[i] < 128) k++; return k / (d.length / 4); });
  ok(ink > 0.02 && ink < 0.3, `share of dark dots: ${ink}`);
});
await check("nothing temporary stays in the folder", async () => ok(!fs.readdirSync(dir).some((x) => x.endsWith(".tmp")), "left-over file"));
finish(a); await a.close();
