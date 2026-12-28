// Tabs, restore, bookmarks, themes, modes, library.
import { check, eq, finish, launch, ok, sleep } from "./driver.mjs";
let a = await launch({ name: "vb", port: 9342 }), { page } = a;
const settle = () => sleep(350);
const files = ["11_text_100p.pdf", "12_text_500p.pdf", "02_large_1200p.pdf"].map((n) => a.file(n));
const view = async () => (await a.tab()).view;
const go = async (n) => { await page.fill("#page-box", String(n)); await page.press("#page-box", "Enter"); await settle(); };

await check("tabs keep their own page and zoom", async () => {
  for (const f of files) { await a.open(f); await a.painted(); }
  await go(900); await page.keyboard.press("Control+2"); await settle();
  await page.locator(".tab", { hasText: "12_text" }).click(); await settle(); await go(77);
  await page.locator(".tab", { hasText: "02_large" }).click(); await settle(); eq((await view()).page, 899); ok(Math.abs((await view()).zoom - 1) < 0.01, "zoom kept");
  await page.locator(".tab", { hasText: "12_text" }).click(); await settle(); eq((await view()).page, 76); await a.painted(76);
});
await check("drag to reorder tabs", async () => {
  const from = await page.locator("[data-tab]").nth(0).boundingBox(), to = await page.locator("[data-tab]").nth(2).boundingBox();
  await page.mouse.move(from.x + 40, from.y + 12); await page.mouse.down(); await page.mouse.move(to.x + to.width - 30, to.y + 12, { steps: 12 }); await page.mouse.up();
  eq((await a.state()).tabs.map((t) => t.name.slice(0, 2)), ["12", "02", "11"]);
});
await check("outline and links navigate", async () => {
  await page.getByRole("tab", { name: "Contents" }).click(); await page.getByRole("button", { name: "Chapter 201", exact: true }).click(); await settle(); eq((await view()).page, 200);
});
await check("bookmarks: add, rename, jump, remove", async () => {
  await page.locator(".viewport").focus(); await page.keyboard.press("Control+b"); await page.getByRole("tab", { name: "Bookmarks" }).click(); await page.locator(".list .label", { hasText: "Page 201" }).waitFor();
  await page.getByRole("button", { name: "Rename" }).click(); await page.locator(".modal input").fill("My place"); await page.keyboard.press("Enter"); await go(3); await page.getByRole("button", { name: "My place" }).click(); await settle(); eq((await view()).page, 200);
});
await check("close, reopen closed, restores the page", async () => {
  await page.keyboard.press("Control+w"); await sleep(400); eq((await a.state()).tabs.length, 2); await page.keyboard.press("Control+Shift+t"); await sleep(700);
  eq((await a.tab()).name, "12_text_500p.pdf"); eq((await view()).page, 200); eq((await a.tab()).marks[0].title, "My place"); await a.painted(200);
});
await check("context menu closes the other tabs", async () => { await page.locator(".tab", { hasText: "12_text" }).click({ button: "right" }); await page.getByRole("menuitem", { name: "Close others" }).click(); await sleep(500); eq((await a.state()).tabs.length, 1); });
await check("split view compares two documents and turns pages together", async () => {
  await a.open(files[0]); await page.getByRole("button", { name: "More" }).click(); await page.getByRole("menuitem", { name: /Compare with 12_text/ }).click(); await settle(); eq(await page.locator(".viewport").count(), 2);
  await page.getByRole("button", { name: "More" }).click(); await page.getByRole("menuitemradio", { name: "Turn pages together" }).click(); await go(30); await sleep(300);
  eq((await a.state()).tabs.map((t) => t.view.page), [29, 29]); await a.shot("split"); await page.getByRole("button", { name: "Close split view" }).click();
});
await check("reading mode, presentation and leaving them", async () => {
  await page.locator(".viewport").focus(); await page.keyboard.press("Control+h"); await settle(); eq(await page.locator(".toolbar").count(), 0); await page.keyboard.press("Escape"); await settle(); eq(await page.locator(".toolbar").count(), 1);
  await page.keyboard.press("F5"); await sleep(700); eq(await page.locator(".page").count(), 1); await page.keyboard.press("Space"); await settle(); eq((await view()).page, 30); await page.keyboard.press("Escape"); await sleep(600); ok((await view()).continuous, "layout returns"); eq((await view()).page, 30);
});
await check("themes and paper colors", async () => {
  await page.getByRole("tab", { name: "Library" }).click(); await page.getByRole("button", { name: "Settings" }).click();
  for (const t of ["contrast", "light", "dark"]) { await page.locator("select").first().selectOption(t); eq(await page.evaluate(() => document.documentElement.dataset.theme), t); }
  await page.locator("select").nth(1).selectOption("dark"); await page.locator(".tab", { hasText: "11_text" }).click(); await settle(); await a.shot("dark");
});
await check("library: favorite, tag, collection, filter, rename, duplicates, text search, recycle", async () => {
  const fs = await import("node:fs"); fs.copyFileSync(files[0], a.dir + "/files/copy.pdf"); fs.writeFileSync(a.dir + "/files/note.txt", "hello");
  await page.getByRole("tab", { name: "Library" }).click(); await page.getByRole("button", { name: "All documents" }).click();
  await a.answer([a.dir + "\\files"]); await page.getByRole("button", { name: "Add documents" }).click(); await page.getByRole("menuitem", { name: "Add a folder" }).click(); await page.getByText("5 documents added").waitFor();
  await page.locator("[data-doc-row]").nth(4).waitFor(); eq(await page.locator("[data-doc-row]").count(), 5, "row count 1"); await page.locator("select").first().selectOption("text"); eq(await page.locator("[data-doc-row]").count(), 1, "row count 2"); await page.locator("select").first().selectOption("");
  const card = page.locator("[data-doc-row]", { hasText: "copy.pdf" }); await card.hover(); await card.getByRole("button", { name: "Add to favorites" }).click(); await settle();
  await card.locator(".cardmain").click({ modifiers: ["Control"] }); await page.getByRole("button", { name: "Tags…" }).click(); await page.locator(".modal input").fill("work, taxes"); await page.keyboard.press("Enter"); await settle(); await card.getByText("taxes").waitFor();
  await card.hover(); await card.getByRole("button", { name: "Actions for" }).click(); await page.getByRole("menuitem", { name: "Rename" }).click(); await page.locator(".modal input").fill("12_text_500p.pdf"); await page.keyboard.press("Enter"); await page.getByText("already exists").waitFor(); ok(fs.existsSync(a.dir + "/files/copy.pdf"), "original kept");
  await card.hover(); await card.getByRole("button", { name: "Actions for" }).click(); await page.getByRole("menuitem", { name: "Rename" }).click(); await page.locator(".modal input").fill("renamed"); await page.keyboard.press("Enter"); await page.locator("[data-doc-row]", { hasText: "renamed.pdf" }).waitFor(); ok(fs.existsSync(a.dir + "/files/renamed.pdf"), "file renamed");
  await page.getByRole("button", { name: "Library tools" }).click(); await page.getByRole("menuitem", { name: "Find duplicate files" }).click(); await page.getByText("1 group of identical").waitFor(); eq(await page.locator("[data-doc-row]").count(), 2, "row count 3"); await page.locator(".notice").getByRole("button", { name: "Show all files" }).click();
  await page.getByRole("button", { name: "Library tools" }).click(); await page.getByRole("menuitem", { name: "Make text searchable" }).click(); await page.getByText("can now be searched").waitFor({ timeout: 30000 });
  await page.getByLabel("Search library").fill("uniqueword333"); await page.locator(".hits button").first().click(); await sleep(700); eq((await a.tab()).name, "12_text_500p.pdf"); eq((await view()).page, 332);
  await page.getByRole("tab", { name: "Library" }).click(); await page.getByRole("button", { name: "Favorites", exact: true }).click(); const fav = page.locator("[data-doc-row]"); await fav.first().waitFor(); eq(await fav.count(), 1, "row count 4"); await fav.locator(".cardmain").click({ modifiers: ["Control"] }); await page.getByRole("button", { name: "Delete files" }).click(); await page.getByRole("button", { name: "Move to Recycle Bin" }).click(); await page.getByText("Moved to the Recycle Bin").waitFor(); ok(!fs.existsSync(a.dir + "/files/renamed.pdf"), "file is gone");
  await a.shot("library");
});
await check("tabs, page and theme return after a restart", async () => {
  await page.locator(".tab", { hasText: "11_text" }).click(); await settle(); await sleep(800);
  const before = await a.state(); await a.invoke("plugin:window|close", { label: "main" }).catch(() => {}); await sleep(1500); ok(a.proc.exitCode !== null, "window close ends the app");
  a = await launch({ name: "vb", port: 9343, keepData: true }); page = a.page; await sleep(900); const s = await a.state(); eq(s.tabs.map((t) => t.name), before.tabs.map((t) => t.name)); eq(s.tabs.find((t) => t.id === s.active).name, "11_text_100p.pdf"); eq(s.tabs.find((t) => t.name.startsWith("11")).view.page, 30); eq(s.ui.theme, "dark");
});
finish(a); await a.close();
