// Page edits, undo, close warnings, crash recovery, file drop, changed files.
import { check, eq, finish, launch, ok, sleep } from "./driver.mjs";
import fs from "node:fs";
let a = await launch({ name: "vc", port: 9345 }), { page } = a;
const settle = () => sleep(350), f = a.file("11_text_100p.pdf"), other = a.file("17_mixed_sizes.pdf");
const before = fs.readFileSync(f);
const uids = async () => (await a.tab()).state.pages.map((p) => p.uid);
const closing = () => a.page.evaluate(() => void window.__TAURI_INTERNALS__.invoke("plugin:window|close", { label: "main" }));

await check("rotate, duplicate, delete, blank page, with undo and redo", async () => {
  await a.open(f); await a.painted(); await page.locator(".viewport").focus(); const u0 = await uids(), w0 = (await a.tab()).state.pages[0].w;
  await page.keyboard.press("Control+r"); await settle(); eq((await a.tab()).state.pages[0].h, w0, "rotated page swaps its sides"); ok((await a.tab()).state.dirty, "marked as edited");
  await page.getByRole("button", { name: /^Duplicate/ }).click(); await settle(); eq((await uids()).length, 101);
  await page.getByRole("button", { name: "Page tools" }).click(); await page.getByRole("menuitem", { name: "Insert blank page after" }).click(); await settle(); eq((await uids()).length, 102);
  await page.locator('[data-thumb="0"]').click(); await page.getByRole("button", { name: /^Delete/ }).click(); await settle(); ok(!(await uids()).includes(u0[0]), "deleted page is gone");
  await page.locator(".viewport").focus(); for (let i = 0; i < 4; i++) { await page.keyboard.press("Control+z"); await sleep(150); }
  eq(await uids(), u0); ok(!(await a.tab()).state.dirty, "undoing everything clears the unsaved mark");
  for (let i = 0; i < 4; i++) { await page.keyboard.press("Control+y"); await sleep(150); } eq((await uids()).length, 101);
  for (let i = 0; i < 4; i++) { await page.keyboard.press("Control+z"); await sleep(150); }
});
await check("drag a thumbnail to reorder pages", async () => {
  await page.locator(".thumbs").evaluate((e) => (e.scrollTop = 0)); await sleep(200);
  const u0 = await uids(), p = await page.locator('[data-thumb="0"]').boundingBox(), q = await page.locator('[data-thumb="1"]').boundingBox();
  await page.mouse.move(p.x + 60, p.y + 60); await page.mouse.down(); await page.mouse.move(q.x + 60, q.y + q.height * 0.8, { steps: 10 }); await page.mouse.up(); await settle();
  eq((await uids()).slice(0, 3), [u0[1], u0[0], u0[2]]);
});
await check("insert chosen pages from another PDF", async () => {
  await a.answer(other); await page.getByRole("button", { name: "Page tools" }).click(); await page.getByRole("menuitem", { name: "Insert pages from a PDF" }).click();
  await page.locator(".modal input").fill("7-8"); await page.keyboard.press("Enter"); await sleep(600); const s = (await a.tab()).state.pages; eq(s.length, 102); ok(s.some((p) => Math.round(p.w) === 2384), "large page inserted");
});
await check("closing an edited tab asks first (old bug 10)", async () => {
  await page.keyboard.press("Control+w"); await page.getByText("Save changes").or(page.locator(".modal")).first().waitFor(); await a.shot("unsaved"); await page.keyboard.press("Escape"); await settle(); eq((await a.state()).tabs.length, 1);
});
await check("closing the window with unsaved edits asks first (old bug 10)", async () => {
  await closing(); await page.locator(".modal").waitFor(); await page.keyboard.press("Escape"); await sleep(500); eq(a.proc.exitCode, null); eq((await a.state()).tabs.length, 1);
});
await check("edits survive a crash and can be restored", async () => {
  const u = await uids(); await sleep(1200); a.proc.kill(); await sleep(1200);
  a = await launch({ name: "vc", port: 9346, keepData: true }); page = a.page; await page.getByText("Restore unsaved edits?").waitFor(); await page.getByRole("button", { name: "Restore edits" }).click(); await sleep(700);
  eq((await uids()).length, u.length); ok((await a.tab()).state.dirty, "still unsaved"); eq((await uids()).slice(0, 3), u.slice(0, 3));
});
await check("a file changed or removed on disk is reported", async () => {
  await a.open(other); await a.painted(); fs.renameSync(other, other + ".moved"); await page.evaluate(() => window.dispatchEvent(new Event("focus"))); await sleep(500); eq((await a.tab()).disk, "missing"); fs.renameSync(other + ".moved", other);
  await page.evaluate(() => window.dispatchEvent(new Event("focus"))); await sleep(500); eq((await a.tab()).disk, "ok");
});
await check("discarding closes the window, and the original file was never touched", async () => {
  await closing(); await page.locator(".modal").waitFor(); await page.getByRole("button", { name: "Do not save" }).click(); await sleep(1500); ok(a.proc.exitCode !== null, "app ended"); ok(before.equals(fs.readFileSync(f)), "file changed");
});
finish(a); await a.close();
