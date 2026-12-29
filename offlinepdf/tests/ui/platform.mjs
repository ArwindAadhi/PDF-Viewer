// Windows specifics: very long paths, read-only and locked files, names with special characters, network paths, several documents at start.
import { check, eq, finish, launch, ok, sleep, fixtures } from "./driver.mjs";
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
const src = path.join(fixtures, "01_ordinary.pdf");
let a = await launch({ name: "plat", port: 9358 }), { page } = a; const dir = path.join(a.dir, "files");
const rotate = async () => { await page.getByRole("button", { name: /^Rotate .* right/i }).first().click(); await page.waitForFunction(() => { const s = window.offlinepdf.state(); return s.tabs.find((t) => t.id === s.active).state.dirty; }); };
const isPdf = (f) => fs.readFileSync(f).subarray(0, 5).toString() === "%PDF-";
await check("a path of more than 300 characters opens, is remembered and saves a copy", async () => {
  let d = dir; while (d.length < 300) d = path.join(d, "a folder with a rather long name 0123456789"); fs.mkdirSync("\\\\?\\" + d, { recursive: true });
  const f = path.join(d, "deep.pdf"); fs.copyFileSync(src, "\\\\?\\" + f); await a.open(f); await a.painted(); ok((await a.tab()).path.length > 300, "path kept");
  const to = path.join(d, "copy.pdf"), t = await a.tab(); await a.invoke("save_as", { doc: t.id, path: to }).catch(async () => { await a.answer(to); await page.keyboard.press("Control+Shift+s"); }); await sleep(1500); ok(isPdf("\\\\?\\" + to), "copy written");
});
await check("names with other scripts, emoji, # % & and trailing dots in folders", async () => {
  for (const n of ["தமிழ் ஆவணம்.pdf", "日本語 & 100% #1.pdf", "📄 emoji.pdf", "it's (a) [test];.pdf"]) { const f = path.join(dir, n); fs.copyFileSync(src, f); await a.open(f); await a.painted(); eq((await a.tab()).name, n); }
});
await check("a file that another program holds open for writing can be read", async () => {
  const f = path.join(dir, "held.pdf"); fs.copyFileSync(src, f); const h = fs.openSync(f, "r+"); try { await a.open(f); await a.painted(); eq((await a.tab()).name, "held.pdf"); } finally { fs.closeSync(h); }
});
await check("a locked file gives a clear message instead of a crash", async () => {
  const f = path.join(dir, "locked.pdf"); fs.copyFileSync(src, f);
  const p = spawn("powershell", ["-NoProfile", "-Command", `$h=[IO.File]::Open('${f}','Open','ReadWrite','None'); 'locked'; Start-Sleep 6; $h.Close()`]); await new Promise((r) => p.stdout.once("data", r));
  const n = (await a.state()).tabs.length; await a.open(f); await sleep(400); eq((await a.state()).tabs.length, n); ok(/locked\.pdf/.test(await page.locator("body").innerText()), "message names the file"); await a.shot("locked"); p.kill();
});
await check("a read-only file opens and is never overwritten", async () => {
  const f = path.join(dir, "ro.pdf"); fs.copyFileSync(src, f); fs.chmodSync(f, 0o444); const before = fs.readFileSync(f); await a.open(f); await a.painted(); await rotate(); await sleep(300);
  await page.locator(".viewport").focus(); await page.keyboard.press("Control+s"); await sleep(500); const b = page.getByRole("button", { name: "Replace the original" }); if (await b.count()) await b.click(); await sleep(900);
  await a.shot("readonly"); ok(before.equals(fs.readFileSync(f)), "file changed"); ok(/read-only/i.test(await page.locator("body").innerText()), "says read-only"); fs.chmodSync(f, 0o666);
});
await check("a network path opens", async () => {
  const unc = "\\\\localhost\\" + dir[0] + "$" + dir.slice(2); if (!fs.existsSync(unc)) { console.log("  BLOCKED: this account may not use \\\\localhost\\D$"); return; }
  fs.copyFileSync(src, path.join(dir, "net.pdf")); await a.open(path.join(unc, "net.pdf")); await a.painted(); ok((await a.tab()).path.startsWith("\\\\"), (await a.tab()).path);
});
await a.close();
await check("several files on the command line open as tabs", async () => {
  a = await launch({ name: "plat2", port: 9359, args: [src, path.join(fixtures, "17_mixed_sizes.pdf"), path.join(fixtures, "does not exist.pdf")] }); page = a.page; await a.painted(); await sleep(600); eq((await a.state()).tabs.map((t) => t.name), ["01_ordinary.pdf", "17_mixed_sizes.pdf"]); ok((await a.state()).active, "one is shown");
});
await a.close();
await check("the licences of the libraries can be read in the settings", async () => {
  a = await launch({ name: "plat4", port: 9359 }); page = a.page; await page.getByRole("button", { name: "Settings" }).first().click(); await page.getByText("Open-source licences").click(); await sleep(600); const t = await page.locator(".licenses").innerText(); ok(/PDFium/.test(t) && /tauri/.test(t) && t.length > 50000, `${t.length} characters`); await a.shot("licenses"); await a.close();
});
await check("on a display scaled to 150 % pages are drawn with that many more pixels", async () => {
  process.env.EXTRA_ARGS = "--force-device-scale-factor=1.5"; a = await launch({ name: "plat3", port: 9359 }); page = a.page; await a.open(a.file("01_ordinary.pdf")); await a.painted(); await sleep(400);
  const r = await page.evaluate(() => { const c = document.querySelector('.page[data-index="0"] canvas'), b = c.getBoundingClientRect(); return [devicePixelRatio, c.width / b.width]; }); eq(r[0], 1.5); ok(Math.abs(r[1] - 1.5) < 0.02, `scale ${r[1]}`);
});
finish(a); await a.close();
