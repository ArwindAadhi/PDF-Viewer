// The library: filters, files moved by other programs, backup and restore, and thousands of documents.
import { check, eq, finish, launch, ok, sleep } from "./driver.mjs";
import { writePdf } from "./pdfs.mjs";
import fs from "node:fs";
import path from "node:path";
const a = await launch({ name: "li", port: 9357 }), { page } = a;
const p = (...n) => path.join(a.dir, "files", ...n), rows = page.locator("[data-doc-row]"), all = async () => { await page.getByRole("tab", { name: "Library" }).click(); await page.getByRole("button", { name: "All documents" }).click(); };
const addFolder = async (d) => { await a.answer([d]); await page.getByRole("button", { name: "Add documents" }).click(); await page.getByRole("menuitem", { name: "Add a folder" }).click(); };
const small = (f, t) => writePdf(f, ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Title (${t}) >>`]);
const card = (n) => page.locator("[data-doc-row]", { hasText: n });

await check("filter by folder, extension and what a file can become", async () => {
  fs.mkdirSync(p("work", "deep"), { recursive: true }); fs.mkdirSync(p("home")); small(p("work", "plan.pdf"), "a"); small(p("work", "deep", "old plan.pdf"), "bb"); fs.writeFileSync(p("home", "note.txt"), "hello"); fs.writeFileSync(p("home", "table.csv"), "a,b\n1,2"); await all(); await addFolder(p()); await rows.nth(3).waitFor();
  const type = page.getByLabel("File type"), folder = page.getByLabel("Folder", { exact: true }), into = page.getByLabel("Can be converted to"); await type.selectOption(".csv"); eq(await rows.count(), 1); await type.selectOption(""); await folder.selectOption(p("work")); eq(await rows.count(), 2, "folder with subfolder"); await folder.selectOption(p("work", "deep")); eq(await rows.count(), 1); await folder.selectOption("");
  await into.selectOption("xlsx"); const t = await rows.allInnerTexts(); ok(t.some((x) => x.includes("table.csv")) && !t.some((x) => x.includes("note.txt")), t.join()); await into.selectOption(""); eq(await rows.count(), 4); await a.shot("library-filters");
});
await check("a file moved by another program keeps its tags and reading history", async () => {
  await card("plan.pdf").first().locator(".cardmain").waitFor(); const id = (await a.invoke("library")).find((r) => r.name === "plan.pdf").id; await a.invoke("tag", { ids: [id], add: ["keep me"], remove: [] });
  fs.renameSync(p("work", "plan.pdf"), p("home", "final plan.pdf")); await a.open(p("home", "final plan.pdf")); await a.painted(); await all(); await card("final plan.pdf").getByText("keep me").waitFor(); eq((await a.invoke("library")).filter((r) => r.kind === "pdf").length, 2, "no second entry");
});
await check("a missing file can be found by hand; a wrong kind is refused", async () => {
  fs.copyFileSync(p("work", "deep", "old plan.pdf"), p("home", "elsewhere.pdf")); fs.utimesSync(p("home", "elsewhere.pdf"), new Date(), new Date(2020, 1, 1)); fs.rmSync(p("work", "deep", "old plan.pdf")); await page.getByRole("button", { name: "Home" }).click(); await all(); const c = card("old plan.pdf"); await c.getByText("File not found").waitFor(); await c.locator(".cardmain").click();
  await a.answer(p("home", "note.txt")); await page.getByRole("button", { name: "Find the file…" }).click(); await page.getByText("is not a PDF file").waitFor(); await c.locator(".cardmain").click(); await a.answer(p("home", "elsewhere.pdf")); await page.getByRole("button", { name: "Find the file…" }).click(); await card("elsewhere.pdf").waitFor(); eq(await card("old plan.pdf").count(), 0);
});
await check("backup, change, restore: the earlier state returns and nothing is lost", async () => {
  await page.getByRole("button", { name: "Settings" }).click(); await a.answer(p("backup.db")); await page.getByRole("button", { name: "Back up library…" }).click(); await page.getByText("Library backed up").waitFor(); const id = (await a.invoke("library")).find((r) => r.name === "final plan.pdf").id; await a.invoke("tag", { ids: [id], add: ["later"], remove: ["keep me"] });
  await a.answer(p("home", "note.txt")); await page.getByRole("button", { name: "Restore library…" }).click(); await page.getByRole("button", { name: "Replace", exact: true }).click(); await page.getByText("not a backup of an OfflinePDF library").waitFor(); eq((await a.invoke("library")).find((r) => r.id === id).tags, ["later"], "nothing changed");
  await a.answer(p("backup.db")); await page.getByRole("button", { name: "Restore library…" }).click(); await page.getByRole("button", { name: "Replace", exact: true }).click(); await page.getByText("The library was restored").waitFor(); eq((await a.invoke("library")).find((r) => r.id === id).tags, ["keep me"]); eq(fs.readdirSync(path.join(a.dir, "data", "backups")).length, 1, "earlier library kept");
});
await check("3000 documents: adding, opening the list, searching and scrolling stay quick", async () => {
  fs.mkdirSync(p("many")); for (let i = 0; i < 3000; i++) small(p("many", `Document ${String(i).padStart(4, "0")}.pdf`), "x".repeat(i % 50) + i); await all(); let t = performance.now(); await addFolder(p("many")); await page.getByText("3000 documents added").waitFor({ timeout: 60000 }); const add = performance.now() - t;
  await page.getByRole("button", { name: "Home" }).click(); t = performance.now(); await page.getByRole("button", { name: "All documents" }).click(); await rows.nth(20).waitFor(); const open = performance.now() - t; t = performance.now(); await page.getByLabel("Search library").fill("Document 2999"); await page.waitForFunction(() => document.querySelectorAll("[data-doc-row]").length === 1); const find = performance.now() - t; await page.getByLabel("Search library").fill("");
  await rows.nth(20).waitFor(); await page.locator("main").evaluate((m) => (m.scrollTop = m.scrollHeight)); await rows.nth(300).waitFor(); console.log(`  ms add ${Math.round(add)}, list ${Math.round(open)}, find ${Math.round(find)}`); ok(open < 1500 && find < 1000, "quick enough");
});
finish(a); await a.close();
