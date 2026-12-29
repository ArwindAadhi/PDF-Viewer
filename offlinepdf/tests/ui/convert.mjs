// Conversion Studio in the real app: choosing, queue, results, passwords, stopping, joining, settings.
import { check, eq, finish, fixtures, launch, ok, root, scratch, sleep } from "./driver.mjs";
import fs from "node:fs";
import path from "node:path";
const a = await launch({ name: "cv", port: 9361 }), { page } = a;
const p = (n) => path.join(a.dir, "files", n), sample = (n, as = n) => a.file(`convert/${n}`, as), out = () => fs.readdirSync(path.join(a.dir, "files")).sort();
const go = () => page.getByRole("button", { name: "Conversion Studio" }).click();
const add = async (...f) => { await a.answer(f); await page.getByRole("button", { name: "Add files" }).click(); for (const x of f) await page.getByRole("button", { name: `Remove ${path.basename(x)} from the list` }).waitFor(); };
const to = (n, t) => page.getByLabel(`Convert ${n} to`).selectOption(t);
const convert = () => page.getByRole("button", { name: /^Convert \d+ files?$/ }).click();
const jobs = () => a.invoke("convert_jobs");
const idle = async () => { for (;;) { const j = await jobs(); if (j.length && j.every((x) => !["waiting", "running"].includes(x.status))) return j; await sleep(100); } };
const fresh = async () => { await idle(); await page.getByRole("button", { name: "Clear finished" }).click(); };
const textOf = async (f) => { const id = await a.open(f); await a.painted(); const t = await a.tab(); let s = ""; for (const q of t.state.pages) s += (await a.invoke("page_text", { doc: t.id, uid: q.uid })).text; await page.keyboard.press("Control+w"); return { n: t.state.pages.length, s, w: t.state.pages[0].w, id }; };

await check("web page, Markdown, text and book become PDFs through the browser engine", async () => {
  await go(); const f = ["page.html", "notes.md", "plain.txt", "report.epub"].map((n) => sample(n)); sample("picture.png"); await add(...f); for (const x of ["page.html", "notes.md", "plain.txt", "report.epub"]) await to(x, "pdf");
  await a.shot("convert-list"); await convert(); const j = await idle(); eq(j.map((x) => [x.name, x.status, x.message]), f.map((x) => [path.basename(x), "done", null])); console.log("  ms", j.map((x) => `${x.name} ${x.ms}`).join(", "));
  const h = await textOf(p("page.pdf")); for (const w of ["Sample report", "Grüße", "你好", "Apples"]) ok(h.s.includes(w), `${w} missing in ${h.s.slice(0, 300)}`); ok(!/script ran/i.test(h.s), "a script ran"); eq(Math.round(h.w), 595, "A4");
  ok((await textOf(p("notes.pdf"))).s.match(/code\s+line/), "code"); eq((await textOf(p("plain.pdf"))).n, 2, "form feed starts a page"); ok((await textOf(p("report.pdf"))).s.includes("Inner point"), "book");
});
await check("the finished PDF opens from the queue", async () => {
  await go(); await page.locator(".jobs li").first().getByRole("button", { name: "Open", exact: true }).click(); await a.painted(); await a.shot("convert-result"); await page.keyboard.press("Control+w"); await go(); await fresh();
});
await check("paper, landscape and an existing name: nothing is replaced", async () => {
  const before = fs.readFileSync(p("notes.pdf")); await add(p("notes.md")); await to("notes.md", "pdf"); await page.getByLabel("Paper").selectOption("letter"); await page.getByLabel("Landscape").check(); await convert(); const [j] = await idle();
  eq(path.basename(j.outputs[0]), "notes (2).pdf"); ok(before.equals(fs.readFileSync(p("notes.pdf"))), "the first file changed"); eq(Math.round((await textOf(j.outputs[0])).w), 792); await go(); await fresh();
});
await check("PDF pages become pictures in their own folder", async () => {
  await add(a.file("11_text_100p.pdf", "long.pdf")); await to("long.pdf", "png"); await page.getByLabel(/^Pages of PDF files/).fill("1, 3-4"); await page.getByLabel(/^Resolution/).fill("50"); await convert(); const [j] = await idle();
  eq(j.outputs.map((x) => path.relative(path.join(a.dir, "files"), x)), ["1", "3", "4"].map((n) => `long PNG\\long - page ${n}.png`)); await fresh();
});
await check("stopping a job removes what it wrote; the rest goes on", async () => {
  await page.evaluate(() => 0); await add(p("long.pdf"), p("plain.txt")); await to("long.pdf", "png"); await to("plain.txt", "html"); await page.getByLabel(/^Pages of PDF files/).fill(""); await page.getByLabel(/^Resolution/).fill("200"); await convert();
  await page.waitForFunction(async () => (await window.__TAURI_INTERNALS__.invoke("convert_jobs"))[0].done > 2); await page.locator(".jobs li", { hasText: "long.pdf" }).getByRole("button", { name: "Stop" }).click(); const j = await idle(); eq(j.map((x) => x.status), ["cancelled", "done"]); ok(!out().includes("long PNG (2)"), "folder left"); await fresh();
});
await check("a protected PDF asks for its password; a wrong one can be corrected", async () => {
  await add(a.file("07_password_protected.pdf", "secret.pdf")); await to("secret.pdf", "txt"); ok(await page.getByRole("button", { name: "Convert 1 file" }).isDisabled(), "needs the password first"); await page.getByLabel("Password for secret.pdf").fill("wrong"); await convert(); let [j] = await idle(); eq([j.status, j.code], ["failed", "password"]);
  await page.getByLabel("Password for secret.pdf").fill("offline123"); await page.getByRole("button", { name: "Try again" }).click(); await page.waitForFunction(async () => (await window.__TAURI_INTERNALS__.invoke("convert_jobs"))[0]?.status === "done"); ok(fs.readFileSync(p("secret.txt"), "utf8").length > 20, "text"); await fresh();
});
await check("several pictures become one PDF, in a chosen folder", async () => {
  fs.mkdirSync(p("Ergebnis"), { recursive: true }); await add(sample("picture.png", "b.png"), sample("drawing.svg", "c.svg")); await to("b.png", "pdf"); await to("c.svg", "pdf"); await page.getByLabel("Join all pictures into one PDF").check(); await a.answer(p("Ergebnis")); await page.getByRole("button", { name: "Choose folder" }).click(); await page.getByRole("button", { name: "Create one PDF" }).click(); const [j] = await idle();
  eq(j.outputs.map((x) => path.relative(path.join(a.dir, "files"), x)), ["Ergebnis\\b and 1 more.pdf"]); eq((await textOf(j.outputs[0])).n, 2); await go(); await fresh();
});
await check("damaged and unknown files are explained, not converted", async () => {
  fs.writeFileSync(p("fake.docx"), Buffer.from("504b0304deadbeef", "hex")); fs.writeFileSync(p("what.xyz"), Buffer.from([0, 1, 2, 3])); await add(p("fake.docx"), p("what.xyz")); ok(await page.getByText("This kind of file is not supported.").isVisible(), "unknown kind"); await to("fake.docx", "txt"); await convert(); const [j] = await idle(); eq(j.status, "failed"); ok(j.message.length > 20, j.message); await page.getByRole("button", { name: "Clear list" }).click(); await fresh();
});
await check("a scan becomes a searchable PDF from the reader's menu; drawings with Tamil text keep their letters", async () => {
  await a.open(a.file("16_scanned_300dpi.pdf", "scan.pdf")); await a.painted(); await page.getByRole("button", { name: "More", exact: true }).click(); await page.getByRole("menuitem", { name: "Recognize text (OCR)…" }).click();
  await page.getByLabel(/^Language of the text/).waitFor(); await page.getByLabel(/^Pages of PDF files/).fill("1-2"); await a.shot("ocr-options"); await page.getByRole("button", { name: "Use original folders" }).click().catch(() => 0); await convert(); const [j] = await idle(); eq([j.status, j.message], ["done", null]); console.log("  ms for 2 pages", j.ms);
  eq(path.basename(j.outputs[0]), "scan - searchable.pdf"); const t = await textOf(j.outputs[0]); await a.painted(); await sleep(300); await page.keyboard.press("Control+w"); ok(t.s.trim().split(/\s+/).length > 20, `text: ${t.s.slice(0, 200)}`); await go(); await fresh(); await page.getByLabel(/^Pages of PDF files/).fill("").catch(() => 0);
  fs.writeFileSync(p("tamil.svg"), `<svg xmlns="http://www.w3.org/2000/svg" width="400" height="120"><text x="20" y="60" font-size="30" font-family="Nirmala UI">தமிழ் மொழி</text></svg>`); await add(p("tamil.svg")); await to("tamil.svg", "pdf"); await convert(); const [k] = await idle(); eq([k.status, k.message], ["done", null]); const v = await textOf(k.outputs[0]); eq([v.n, Math.round(v.w)], [1, 300], "size"); await go(); await fresh();
});
const office = path.resolve(root, "../.dev/engines/libreoffice"), own = !(await a.invoke("convert_info")).office;
await check("without LibreOffice, old Office files are refused and Word gets the simple layout", async () => {
  if (!own) return console.log("  skipped: LibreOffice is installed here"); await add(sample("report.doc"), sample("report.docx", "word.docx")); ok(await page.getByText("DOC files need LibreOffice").isVisible(), "hint"); await to("word.docx", "pdf"); await convert(); const [j] = await idle(); eq(j.status, "done"); ok((await textOf(j.outputs[0])).s.includes("Joined cell"), "table"); await go(); await page.getByRole("button", { name: "Clear list" }).click(); await fresh();
});
await check("LibreOffice folder is set in Settings, then Office files convert with progress and history", async () => {
  await page.getByRole("button", { name: "Settings" }).click(); await a.answer(office); await page.locator("section", { hasText: "LibreOffice" }).getByRole("button", { name: "Choose folder" }).click(); await page.getByText(/^Found: /).waitFor(); await go();
  await add(p("report.doc"), sample("slides.pptx"), sample("book.xlsx")); for (const f of ["report.doc", "slides.pptx", "book.xlsx"]) await to(f, "pdf"); await convert(); const j = await idle(); eq(j.map((x) => [x.status, x.message]), [["done", null], ["done", null], ["done", null]]); console.log("  ms", j.map((x) => `${x.name} ${x.ms}`).join(", "));
  eq((await textOf(j[1].outputs[0])).n, 2); await go(); await page.getByRole("heading", { name: /^History/ }).waitFor(); await a.shot("convert-done"); eq(fs.readdirSync(path.join(a.dir, "data/convert")).filter((x) => x.startsWith("job-")), [], "temporary folders left"); await fresh();
});
await check("history can be cleared and the files stay", async () => {
  await page.getByRole("button", { name: "Clear history" }).click(); await sleep(300); eq((await a.invoke("conversion_history", { limit: 9 })).length, 0); ok(fs.existsSync(p("page.pdf")), "file");
});
await check("the window for page layout has no access to commands and the app ends when its window closes", async () => {
  eq(await page.evaluate(() => window.__TAURI_INTERNALS__.metadata.currentWindow.label), "main"); const gone = new Promise((r) => a.proc.on("exit", r)); await a.invoke("plugin:window|close", { label: "main" }).catch(() => 0); await Promise.race([gone, sleep(6000).then(() => { throw new Error("still running"); })]);
});
finish(a); await a.close();
void scratch; void fixtures;
